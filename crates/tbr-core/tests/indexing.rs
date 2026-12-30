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

#[test]
fn search_preserves_mixed_words_and_migrates_legacy_rows() -> Result<()> {
    let fixture = tempfile::tempdir()?;
    let dir = fixture.path().to_path_buf();
    let path = dir.join("mixed.txt");
    fs::write(
        &path,
        format!(
            "读书笔记\n我在学Rust编程\n甲，乙\n甲乙，后来乙丙\n{}关键位置",
            "𠮷".repeat(500)
        ),
    )?;
    let db = dir.join("library.sqlite");
    let (_, config) = load_config(None, dir.join("tbr.toml"), &dir, &dir)?;
    let mut store = AnnotationStore::open(&db)?;
    let mut index = LibraryIndex::open(&db)?;
    let reader = Reader::open(&path, &config, &mut store)?;
    reader.index(&store, &mut index)?;
    drop(index);
    Connection::open(&db)?.execute_batch("drop table library_format; delete from library_fts;")?;
    for _ in 0..2 {
        let index = LibraryIndex::open(&db)?;
        for term in ["书", "rust", "学Rust编程", "甲乙", "𠮷"] {
            assert_eq!(index.search(term, 10)?.len(), 1, "{term}");
        }
        assert!(index.search("甲乙丙", 10)?.is_empty());
        let hits = index.search("关键位置", 10)?;
        let (offset, text) = hits[0].preview("关键位置");
        assert_eq!(offset, 500);
        assert!(text.contains("关键位置"));
    }
    Ok(())
}

#[test]
fn scope_filters_regular_and_cross_window_hits_before_limit() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path().to_path_buf();
    let db = root.join("books.sqlite");
    let (_, config) = load_config(None, root.join("tbr.toml"), &root, &root)?;
    let mut store = AnnotationStore::open(&db)?;
    let mut index = LibraryIndex::open(&db)?;
    let first = root.join("one.txt");
    let second = root.join("two.txt");
    fs::write(&first, format!("{}跨界\n\n第二行", "甲".repeat(12287)))?;
    fs::write(&second, "第二行")?;
    let a = Reader::open(&first, &config, &mut store)?;
    let b = Reader::open(&second, &config, &mut store)?;
    assert_eq!(a.index(&store, &mut index)?, 3);
    b.index(&store, &mut index)?;
    assert_eq!(index.search("第二行", 10)?.len(), 2);
    for book in [&a, &b] {
        let hits = index.search_in("第二行", 1, Some(book.book_id()))?;
        assert_eq!(&hits[0].book_id, book.book_id());
    }
    assert!(index.search_in("跨界", 1, Some(b.book_id()))?.is_empty());
    assert_eq!(
        index.search_in("跨界", 1, Some(a.book_id()))?[0].offset,
        12287
    );
    Ok(())
}
