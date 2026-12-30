use std::{fs, io::Write, path::PathBuf};

use anyhow::Result;
use tbr_core::{
    annotations::{AnnotationStore, BookId},
    config::load_config,
    library::LibraryIndex,
    reader::{Location, Reader, Selection},
};
use zip::{ZipWriter, write::SimpleFileOptions};

struct Fixture(PathBuf);
impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn reader_shares_legacy_history_anchors_and_index() -> Result<()> {
    let dir = std::env::temp_dir().join(format!("tbr-reader-{}", std::process::id()));
    fs::create_dir(&dir)?;
    let _fixture = Fixture(dir.clone());
    let path = dir.join("sample.txt");
    fs::write(&path, "一𠮷🙂文\n第二行\n")?;
    let db = dir.join("tbr-plus.sqlite");
    let (_, config) = load_config(None, dir.join("tbr.toml"), &dir, &dir)?;
    let mut store = AnnotationStore::open(&db)?;
    let mut index = LibraryIndex::open(&db)?;
    let mut reader = Reader::open(&path, &config, &mut store)?;
    reader.navigate(
        &config,
        Location {
            chapter: 0,
            line: 1,
            offset: 1,
        },
    )?;
    assert!(
        reader
            .navigate(
                &config,
                Location {
                    chapter: 9,
                    line: 0,
                    offset: 0
                }
            )
            .is_err()
    );
    reader.annotate(
        &mut store,
        Selection {
            line: 0,
            start: 1,
            end_line: 1,
            end: 2,
        },
        "yellow",
        Some("笔记".into()),
        vec!["标记".into()],
    )?;
    reader.index(&store, &mut index)?;
    assert!(!index.search("标记", 5)?.is_empty());
    let id = BookId::from_file(&path, "sample.txt", None)?;
    assert_eq!(store.list_for_book(&id)?[0].anchor.quote(), "𠮷🙂文\n第二");
    drop(reader);
    let reopened = Reader::open(&path, &config, &mut store)?;
    assert_eq!(reopened.chapter().location.line, 1);
    assert_eq!(reopened.chapter().location.offset, 1);
    assert_eq!(reopened.notes(&store)?[0].quote, "𠮷🙂文\n第二");
    assert!(reopened.markdown(&store)?.contains("笔记"));

    let epub = dir.join("sample.epub");
    let mut zip = ZipWriter::new(fs::File::create(&epub)?);
    for entry in [
        "META-INF/container.xml",
        "OEBPS/content.opf",
        "OEBPS/toc.ncx",
        "OEBPS/chapter.xhtml",
    ] {
        zip.start_file(entry, SimpleFileOptions::default())?;
        zip.write_all(&fs::read(
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../tests/fixtures/minimal_epub")
                .join(entry),
        )?)?;
    }
    zip.finish()?;
    let mut epub_reader = Reader::open(&epub, &config, &mut store)?;
    let contents = epub_reader.contents();
    assert_eq!(contents[0].title, "第一章");
    epub_reader.navigate_contents(&config, contents[0].index)?;
    assert!(epub_reader.navigate_contents(&config, 999).is_err());
    let chapter = epub_reader.chapter();
    assert_eq!(chapter.toc_index, Some(0));
    assert_eq!(chapter.title, "Fixture EPUB");
    assert_eq!(chapter.count, 1);
    assert!(!epub_reader.window(0)?.is_empty());
    Ok(())
}

#[test]
fn renamed_text_recovers_notes_and_position_but_live_copies_stay_separate() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path().to_path_buf();
    let (_, config) = load_config(None, root.join("tbr.toml"), &root, &root)?;
    let mut store = AnnotationStore::open(&root.join("books.sqlite"))?;
    let original = root.join("original.txt");
    let renamed = root.join("改名.txt");
    let copy = root.join("copy.txt");
    fs::write(&original, "第一行\n第二行")?;
    let mut book = Reader::open(&original, &config, &mut store)?;
    book.navigate(
        &config,
        Location {
            chapter: 0,
            line: 1,
            offset: 1,
        },
    )?;
    book.annotate(
        &mut store,
        Selection {
            line: 1,
            start: 0,
            end_line: 1,
            end: 2,
        },
        "green",
        None,
        vec!["读书".into(), "摘录".into()],
    )?;
    drop(book);
    fs::copy(&original, &copy)?;
    assert!(
        Reader::open(&copy, &config, &mut store)?
            .notes(&store)?
            .is_empty()
    );
    fs::rename(&original, &renamed)?;
    for _ in 0..2 {
        let book = Reader::open(&renamed, &config, &mut store)?;
        assert_eq!(book.chapter().location.line, 1);
        assert_eq!(book.chapter().location.offset, 1);
        assert_eq!(book.notes(&store)?[0].tags.len(), 2);
    }
    fs::rename(&renamed, &original)?;
    assert_eq!(
        Reader::open(&original, &config, &mut store)?.notes(&store)?[0].quote,
        "第二"
    );
    Ok(())
}

#[test]
fn bookshelf_retains_favorites_beyond_the_history_limit() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path().to_path_buf();
    let (_, config) = load_config(None, root.join("tbr.toml"), &root, &root)?;
    for i in 0..23 {
        let path = root.join(format!("book-{i}.txt"));
        fs::write(&path, "阅读")?;
        config.save_reading(&mut config.reading(path.to_str().unwrap())?.get())?;
    }
    assert_eq!(config.history(None, None)?.len(), 20);
    let books = config.bookshelf()?;
    assert_eq!(books.len(), 23);
    let key = books.last().unwrap().key;
    config.set_favorite(key, true)?;
    drop(config);
    let (_, config) = load_config(None, root.join("tbr.toml"), &root, &root)?;
    assert!(
        config
            .bookshelf()?
            .iter()
            .any(|book| book.key == key && book.favorite)
    );
    config.set_favorite(key, false)?;
    assert!(!config.bookshelf()?.iter().any(|book| book.favorite));
    assert!(config.reading_by_id(-1).is_err());
    Ok(())
}
