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
    let epub_reader = Reader::open(&epub, &config, &mut store)?;
    let chapter = epub_reader.chapter();
    assert_eq!(chapter.title, "Fixture EPUB");
    assert_eq!(chapter.count, 1);
    assert!(!epub_reader.window(0)?.is_empty());
    Ok(())
}
