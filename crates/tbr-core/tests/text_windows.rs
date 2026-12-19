use std::fs;

use anyhow::Result;
use tbr_core::{
    annotations::{Anchor, AnnotationStore, BookId},
    common::txt_lines,
    config::load_config,
    reader::{Location, Reader, Selection},
};

#[test]
fn large_utf8_windows_preserve_source_positions_and_annotation_context() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("long.TXT");
    // A four-byte character straddles the decoder's first buffer. Include
    // indentation longer than one buffer and a continuation starting in space.
    let source = format!(
        "{}𠮷🙂{}\r\n{}　第二\0行\r\n{}",
        "x".repeat(65_535),
        " 中国文".repeat(100_000),
        " ".repeat(100_000),
        "\t行尾\r\n".repeat(130),
    );
    fs::write(&path, &source)?;
    let root = dir.path().to_path_buf();
    let (_, config) = load_config(None, root.join("tbr.toml"), &root, &root)?;
    let mut store = AnnotationStore::open(&dir.path().join("library.sqlite"))?;
    let mut reader = Reader::open(&path, &config, &mut store)?;
    let count = reader.chapter().windows;
    assert!(count > 30);
    assert!(reader.window(count).is_err());
    let mut lines = Vec::<String>::new();
    for index in 0..count {
        let rows = reader.window(index)?;
        assert!(rows.len() <= 64);
        assert!(rows.iter().map(|r| r.text.chars().count()).sum::<usize>() <= 12_288);
        for row in rows {
            if row.offset == 0 {
                lines.push(String::new());
            }
            assert_eq!(row.line, lines.len() - 1);
            assert_eq!(row.offset, lines[row.line].chars().count());
            lines[row.line].push_str(&row.text);
        }
    }
    let legacy = txt_lines(&source);
    assert_eq!(
        lines,
        legacy.iter().map(ToString::to_string).collect::<Vec<_>>()
    );

    let boundary = reader.window(6)?[0].offset;
    reader.navigate(
        &config,
        Location {
            chapter: 0,
            line: 0,
            offset: boundary,
        },
    )?;
    let selection = Selection {
        line: 0,
        start: boundary - 2,
        end_line: 0,
        end: boundary + 3,
    };
    let expected = Anchor::new(0, 0, 0, selection.start, 0, selection.end, &legacy).unwrap();
    reader.annotate(&mut store, selection, "yellow", None, vec![])?;
    let id = BookId::from_file(&path, "long.TXT", None)?;
    assert_eq!(store.list_for_book(&id)?[0].anchor, expected);
    drop(reader);
    let reopened = Reader::open(&path, &config, &mut store)?;
    assert_eq!(reopened.chapter().location.offset, boundary);
    assert_eq!(reopened.chapter().window, 6);
    fs::write(&path, "changed")?;
    assert!(reopened.window(0).is_err());
    assert!(reopened.background_index().is_err());
    Ok(())
}

#[test]
fn legacy_encoding_preserves_original_hash_and_cross_window_quotes() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("sample.txt");
    let source = "  中文版电子书阅读测试，开始使用简体中文。\r\n".repeat(2_000);
    let (bytes, _, malformed) = encoding_rs::GBK.encode(&source);
    assert!(!malformed);
    fs::write(&path, &bytes)?;
    let root = dir.path().to_path_buf();
    let (_, config) = load_config(None, root.join("tbr.toml"), &root, &root)?;
    let mut store = AnnotationStore::open(&dir.path().join("library.sqlite"))?;
    let reader = Reader::open(&path, &config, &mut store)?;
    let selection = Selection {
        line: 63,
        start: 15,
        end_line: 64,
        end: 4,
    };
    let anchor = Anchor::new(0, 0, 63, 15, 64, 4, &txt_lines(&source)).unwrap();
    reader.annotate(&mut store, selection, "blue", None, vec![])?;
    let id = BookId::from_file(&path, "sample.txt", None)?;
    assert_eq!(store.list_for_book(&id)?[0].anchor, anchor);
    let tail = reader.window(reader.chapter().windows - 1)?;
    assert_eq!(tail.last().unwrap().line, 2_000);
    assert!(tail.last().unwrap().text.is_empty());
    Ok(())
}
