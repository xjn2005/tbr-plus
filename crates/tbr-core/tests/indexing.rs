use std::{fs, thread};

use anyhow::Result;
use rusqlite::Connection;
use tbr_core::{
    annotations::{AnnotationStore, NewAnnotation},
    config::load_config,
    library::LibraryIndex,
    reader::{Reader, Selection},
};

#[test]
fn split_lines_remain_searchable_across_window_boundaries() -> Result<()> {
    let fixture = tempfile::tempdir()?;
    let dir = &fixture.path().to_path_buf();
    let path = dir.join("sample.txt");
    let db = dir.join("library.sqlite");
    let (_, config) = load_config(None, dir.join("tbr.toml"), dir, dir)?;
    let mut store = AnnotationStore::open(&db)?;
    let mut index = LibraryIndex::open(&db)?;
    // Split the same physical line inside a Chinese phrase and an English word.
    let source = format!(
        "{}真正跨界阅读 {} Needle afterward",
        "甲".repeat(12_285),
        "乙".repeat(12_281)
    );
    fs::write(&path, &source)?;
    let reader = Reader::open(&path, &config, &mut store)?;
    assert_eq!(reader.chapter().windows, 3);
    assert!(reader.window(0)?[0].text.ends_with("真正跨"));
    assert!(reader.window(1)?[0].text.ends_with("Ne"));
    assert_eq!(reader.index(&store, &mut index)?, 3);
    for (query, offset) in [
        ("跨界", 12_287),
        ("真正跨界阅读", 12_285),
        ("needle", 24_574),
    ] {
        let hits = index.search(query, 10)?;
        assert_eq!(hits.len(), 1, "{query}");
        assert_eq!(hits[0].offset, offset, "{query}");
        assert!(hits[0].body.to_lowercase().contains(query));
    }
    for query in ["真正", "阅读", "afterward"] {
        assert_eq!(index.search(query, 10)?.len(), 1, "{query}");
    }
    assert!(index.search("真正跨界后", 10)?.is_empty());
    assert_eq!(reader.index(&store, &mut index)?, 3);
    assert_eq!(index.search("跨界", 10)?.len(), 1);
    drop(reader);
    fs::write(&path, "replacement")?;
    let replacement = Reader::open(&path, &config, &mut store)?;
    replacement.index(&store, &mut index)?;
    assert!(index.search("跨界", 10)?.is_empty());
    Ok(())
}

#[test]
fn notes_only_refresh_their_part_of_a_split_line() -> Result<()> {
    let fixture = tempfile::tempdir()?;
    let dir = &fixture.path().to_path_buf();
    let path = dir.join("sample.txt");
    fs::write(&path, format!("{} needle", "书".repeat(30_000)))?;
    let db = dir.join("library.sqlite");
    let (_, config) = load_config(None, dir.join("tbr.toml"), dir, dir)?;
    let mut store = AnnotationStore::open(&db)?;
    let mut index = LibraryIndex::open(&db)?;
    let reader = Reader::open(&path, &config, &mut store)?;
    let count = reader.chapter().windows;
    assert!(count > 1);
    let last = reader.window(count - 1)?[0].offset;
    let run = |store: &AnnotationStore, index: &mut LibraryIndex| {
        reader.background_index()?.run(store, index, false, |_| {})
    };
    assert_eq!(run(&store, &mut index)?, count);
    assert_eq!(run(&store, &mut index)?, 0);
    let queued = reader.background_index()?;
    let id = reader.annotate(
        &mut store,
        Selection {
            line: 0,
            start: 30_001,
            end_line: 0,
            end: 30_007,
        },
        "yellow",
        Some("footnote".into()),
        vec!["trail".into()],
    )?;
    // Jobs read current data when they start, including changes saved
    // after enqueueing while another book was being indexed.
    assert_eq!(queued.run(&store, &mut index, false, |_| {})?, 1);
    assert_eq!(index.search("trail", 10)?[0].offset, last);
    assert_eq!(reader.index(&store, &mut index)?, count);
    assert_eq!(index.search("footnote", 10)?.len(), 1);
    let old = reader.annotation(&store, id)?;
    store.update(
        id,
        NewAnnotation::new(old.anchor, old.color, Some("amended".into()), vec![]),
    )?;
    assert_eq!(run(&store, &mut index)?, 1);
    assert!(index.search("trail", 10)?.is_empty());
    assert_eq!(index.search("amended", 10)?[0].offset, last);
    store.delete(id)?;
    assert_eq!(run(&store, &mut index)?, 1);
    assert!(index.search("amended", 10)?.is_empty());
    assert_eq!(index.search("needle", 10)?[0].offset, last);
    Ok(())
}

#[test]
fn background_index_reports_progress_and_coexists_with_read_transactions() -> Result<()> {
    let fixture = tempfile::tempdir()?;
    let dir = &fixture.path().to_path_buf();
    let path = dir.join("sample.txt");
    fs::write(&path, "first edition\n".repeat(300))?;
    let db = dir.join("library.sqlite");
    let (_, config) = load_config(None, dir.join("tbr.toml"), dir, dir)?;
    let mut store = AnnotationStore::open(&db)?;
    let mut foreground = LibraryIndex::open(&db)?;
    let reader = Reader::open(&path, &config, &mut store)?;
    let job = reader.background_index()?;
    let worker_store = AnnotationStore::open(&db)?;
    let mut worker = LibraryIndex::open(&db)?;
    let mut snapshot = Connection::open(&db)?;
    let snapshot = snapshot.transaction()?;
    let count = || {
        snapshot.query_row("select count(*) from library_documents", [], |row| {
            row.get::<_, i64>(0)
        })
    };
    assert_eq!(count()?, 0);
    let task = thread::spawn(move || -> Result<_> {
        let mut updates = Vec::new();
        let n = job.run(&worker_store, &mut worker, false, |percent| {
            updates.push(percent)
        })?;
        Ok((n, updates))
    });
    assert!(!reader.window(1)?.is_empty());
    let (n, updates) = task.join().unwrap()?;
    assert_eq!(n, 300);
    assert!(updates.len() > 1);
    assert!(updates.windows(2).all(|pair| pair[0] < pair[1]));
    assert_eq!(updates.last(), Some(&100));
    assert_eq!(count()?, 0);
    snapshot.commit()?;
    assert_eq!(foreground.search("edition", 400)?.len(), 300);
    drop(reader);
    fs::write(&path, "replacement")?;
    let next = Reader::open(&path, &config, &mut store)?;
    assert_eq!(
        next.background_index()?
            .run(&store, &mut foreground, false, |_| {})?,
        1
    );
    assert!(foreground.search("edition", 10)?.is_empty());
    assert_eq!(foreground.search("replacement", 10)?.len(), 1);
    Ok(())
}

#[test]
fn interrupted_index_retries_without_duplicate_hits() -> Result<()> {
    let fixture = tempfile::tempdir()?;
    let dir = &fixture.path().to_path_buf();
    let path = dir.join("sample.txt");
    fs::write(&path, "chapter\n".repeat(200))?;
    let db = dir.join("library.sqlite");
    let (_, config) = load_config(None, dir.join("tbr.toml"), dir, dir)?;
    let mut store = AnnotationStore::open(&db)?;
    let mut index = LibraryIndex::open(&db)?;
    let reader = Reader::open(&path, &config, &mut store)?;
    let connection = Connection::open(&db)?;
    connection.execute_batch(
        "create trigger interrupt after insert on library_documents
         when new.line = 110 begin select raise(abort, 'interrupted'); end;",
    )?;
    let mut progress = Vec::new();
    let first = reader
        .background_index()?
        .run(&store, &mut index, false, |n| progress.push(n));
    assert!(first.is_err());
    assert!(!progress.is_empty());
    assert!(!progress.contains(&100));
    connection.execute_batch("drop trigger interrupt")?;
    assert_eq!(
        reader
            .background_index()?
            .run(&store, &mut index, false, |_| {})?,
        200
    );
    assert_eq!(index.search("chapter", 300)?.len(), 200);
    Ok(())
}
