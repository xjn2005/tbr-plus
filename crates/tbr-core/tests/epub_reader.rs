use std::{fs, io::Write};

use anyhow::Result;
use tbr_core::{
    annotations::AnnotationStore,
    config::load_config,
    reader::{Location, Reader},
};
use zip::{ZipWriter, write::SimpleFileOptions};

// A test-only TrueType font with a single hand-drawn A and a .notdef glyph.
const FONT: &[u8] = include_bytes!("fixtures/reader.ttf");
const IMAGE: &[u8] = include_bytes!("../../../assets/tbr-icon.png");

#[test]
fn epub_windows_preserve_semantics_and_resolve_only_local_assets() -> Result<()> {
    let temp = tempfile::tempdir()?;
    let dir = temp.path().to_path_buf();
    let path = dir.join("styled.epub");
    let mut zip = ZipWriter::new(fs::File::create(&path)?);
    let manifest = r#"<package version="2.0">
        <metadata><meta name="cover" content="image"/><title>Styled EPUB</title><language>zh-CN</language></metadata>
        <manifest>
          <item id="ncx" href="toc.ncx" media-type="application/x-dtbncx+xml"/>
          <item id="one" href="chapter.xhtml" media-type="application/xhtml+xml"/>
          <item id="two" href="second.xhtml" media-type="application/xhtml+xml"/>
          <item id="css" href="Styles/Book%20Style.css" media-type="text/css"/>
          <item id="font" href="Fonts/Test%20Face.ttf" media-type="font/ttf"/>
          <item id="image" href="Images/Art%20Work.png" media-type="image/png"/>
          <item id="bad" href="Images/bad.png" media-type="image/png"/>
          <item id="misc" href="misc.txt" media-type="text/plain"/>
        </manifest>
        <spine toc="ncx"><itemref idref="one"/><itemref idref="two"/></spine>
    </package>"#;
    let first = r#"<html><head>
        <link rel="stylesheet" href="./Styles/Book%20Style.css"/>
        <style>@font-face { font-family: Bad; src: url(misc.txt) }</style>
        </head><body>
          <h1>标题</h1>
          <blockquote><p><strong>重点</strong><em>强调</em><sup>注</sup></p></blockquote>
          <p class="lead" style="font-weight: 700">A</p>
          <p style="font-family: Bad">假字体</p>
          <p>图<img src="Images/./Art%20Work.png#figure"/>例</p>
          <p><svg><image href="Images/Art%20Work.png"/></svg></p>
          <p><img src="Images/bad.png"/><img src="Images/hidden.png"/>
             <img src="https://example.org/img.png"/>
             <img src="../../OEBPS/Images/Art%20Work.png"/></p>
        </body></html>"#;
    let css = r#"@font-face { font-family: 'Reader Test';
            src: url('../Fonts/./Test%20Face.ttf') format('truetype'); }
        .lead { font: italic 400 1.25em 'Reader Test', serif; }"#;
    let long = "𠮷".repeat(25_000);
    let second = format!("<html><body><p><em>{long}</em></p></body></html>");
    for (entry, content) in [
        (
            "META-INF/container.xml",
            include_bytes!("../../../tests/fixtures/minimal_epub/META-INF/container.xml")
                .as_slice(),
        ),
        (
            "OEBPS/toc.ncx",
            include_bytes!("../../../tests/fixtures/minimal_epub/OEBPS/toc.ncx"),
        ),
        ("OEBPS/content.opf", manifest.as_bytes()),
        ("OEBPS/chapter.xhtml", first.as_bytes()),
        ("OEBPS/second.xhtml", second.as_bytes()),
        ("OEBPS/Styles/Book Style.css", css.as_bytes()),
        ("OEBPS/Fonts/Test Face.ttf", FONT),
        ("OEBPS/Images/Art Work.png", IMAGE),
        ("OEBPS/Images/bad.png", b"<html>not an image</html>"),
        ("OEBPS/Images/hidden.png", IMAGE),
        ("OEBPS/misc.txt", FONT),
    ] {
        zip.start_file(entry, SimpleFileOptions::default())?;
        zip.write_all(content)?;
    }
    zip.finish()?;
    assert_eq!(tbr_core::book::epub_cover(&path).as_deref(), Some(IMAGE));

    let (_, config) = load_config(None, dir.join("tbr.toml"), &dir, &dir)?;
    let mut store = AnnotationStore::open(&dir.join("tbr-plus.sqlite"))?;
    let mut reader = Reader::open(&path, &config, &mut store)?;
    let rows = reader.window(0)?;
    let style = |line: usize, kind: &str| {
        rows[line]
            .styles
            .iter()
            .find(|run| run.kind == kind)
            .unwrap_or_else(|| panic!("missing {kind} on {}", rows[line].text))
    };
    assert_eq!(style(0, "h1").end, 2);
    assert_eq!(style(1, "blockquote").end, 5);
    assert_eq!(style(1, "strong").end, 2);
    assert_eq!(style(1, "em").start, 2);
    assert_eq!(style(1, "sup").start, 4);
    assert_eq!(style(2, "weight").value, 700.);
    assert_eq!(style(2, "size").value, 1.25);
    assert_eq!(style(2, "em").end, 1);
    let family = style(2, "font").value as u16;
    assert_eq!(reader.font(family).as_deref(), Some(FONT));
    assert!(reader.font(style(3, "font").value as u16).is_none());
    assert_eq!(style(4, "image").start, 1);
    assert_eq!(reader.image(4, 1).as_deref(), Some(IMAGE));
    assert_eq!(reader.image(5, 0).as_deref(), Some(IMAGE));
    assert!(reader.image(4, 0).is_none());
    assert_eq!(rows[6].text.chars().count(), 4);
    for offset in 0..4 {
        assert!(reader.image(6, offset).is_none());
    }

    reader.navigate(
        &config,
        Location {
            chapter: 1,
            line: 0,
            offset: 24_999,
        },
    )?;
    assert!(reader.font(family).is_none());
    let chapter = reader.chapter();
    assert!(chapter.windows > 1);
    assert_eq!(chapter.window + 1, chapter.windows);
    let mut offset = 0;
    for index in 0..chapter.windows {
        let rows = reader.window(index)?;
        assert_eq!(rows.len(), 1);
        let row = &rows[0];
        assert_eq!((row.line, row.offset), (0, offset));
        let run = &row.styles[0];
        assert_eq!(
            (run.kind, run.start, run.end),
            ("em", 0, row.text.chars().count())
        );
        offset += run.end;
    }
    assert_eq!(offset, long.chars().count());
    reader.navigate(
        &config,
        Location {
            chapter: 0,
            line: 0,
            offset: 0,
        },
    )?;
    assert_eq!(reader.font(family).as_deref(), Some(FONT));
    Ok(())
}
