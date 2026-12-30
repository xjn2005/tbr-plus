//! UI-independent reading session. Positions always count Rust chars in source lines.
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};

use crate::annotations::{
    Anchor, Annotation, AnnotationColor, AnnotationStatus, AnnotationStore, BookId, BookMetadata,
    NewAnnotation, export_book,
};
mod indexing;
mod text;
mod window;
use crate::config::{Configuration, ReadingInfo};
use crate::container::{ContainerManager, load_book, load_container};
use crate::library::LibraryIndex;
use crate::list::Listable;
pub use indexing::IndexJob;
use text::Text;
pub use window::Block;
use window::{MAX_CHARS, MAX_LINES, Position, Source, locate};

pub struct Reader {
    source: Source,
    reading: ReadingInfo,
    id: BookId,
    title: String,
}

#[derive(Serialize, Clone, Copy, Deserialize)]
pub struct Location {
    pub chapter: usize,
    pub line: usize,
    pub offset: usize,
}

#[derive(Serialize)]
pub struct ContentsEntry {
    pub index: usize,
    pub title: String,
    pub level: usize,
}

#[derive(Serialize)]
pub struct Chapter {
    pub toc_index: Option<usize>,
    pub title: String,
    pub heading: Option<String>,
    pub count: usize,
    pub location: Location,
    pub window: usize,
    pub windows: usize,
}

#[derive(Deserialize, Serialize)]
pub struct Selection {
    pub line: usize,
    pub start: usize,
    pub end_line: usize,
    pub end: usize,
}

#[derive(Serialize)]
pub struct Note {
    pub id: i64,
    pub chapter: usize,
    pub selection: Selection,
    pub quote: String,
    pub color: &'static str,
    pub note: Option<String>,
    pub tags: Vec<String>,
    pub starred: bool,
    pub pending: bool,
}

/// Prepare large TXT files before acquiring the desktop's session lock.
pub struct PreparedBook {
    path: PathBuf,
    text: Option<(Text, sha2::Sha256)>,
}

impl PreparedBook {
    pub fn new(path: &Path) -> Result<Self> {
        let path = path.canonicalize()?;
        ensure!(path.is_file(), "请选择书籍文件");
        let filename = path.to_str().context("文件名编码不受支持")?;
        let text = if filename.to_ascii_lowercase().ends_with(".txt") {
            Some(Text::open(&path)?)
        } else {
            None
        };
        Ok(Self { path, text })
    }

    pub fn open(self, config: &Configuration, store: &mut AnnotationStore) -> Result<Reader> {
        let filename = self.path.to_str().context("文件名编码不受支持")?;
        let (source, mut reading, title, id) = if let Some((text, hash)) = self.text {
            let title = crate::container::title_for_filename(filename).to_owned();
            let (id, previous) = store.text_identity(hash, &title, filename)?;
            let mut reading = config.reading(filename)?.get();
            if reading.id() == 0
                && let Some(previous) = previous
            {
                reading = config.reading(&previous)?.get();
                reading.filename = filename.to_owned();
            }
            reading.chapter = 0;
            reading.inner_book = 0;
            (Source::Text(text), reading, title, id)
        } else {
            let manager = ContainerManager::default();
            let mut container = load_container(&manager, filename)?;
            let (book, reading) = load_book(&manager, &mut container, config.reading(filename)?)?;
            let title = book
                .name()
                .unwrap_or_else(|| container.book_name(reading.inner_book))
                .to_owned();
            let id = BookId::from_file(&self.path, &title, None)?;
            (Source::book(book), reading, title, id)
        };
        let at = source.clamp(Position {
            line: reading.line,
            offset: reading.position,
        })?;
        reading.line = at.line;
        reading.position = at.offset;
        store.upsert_book(&id, &title, None, filename)?;
        config.save_reading(&mut reading)?;
        Ok(Reader {
            source,
            reading,
            id,
            title,
        })
    }
}

impl Reader {
    pub fn open(path: &Path, config: &Configuration, store: &mut AnnotationStore) -> Result<Self> {
        PreparedBook::new(path)?.open(config, store)
    }

    pub fn book_id(&self) -> &BookId {
        &self.id
    }

    pub fn current_chapter(&self) -> usize {
        self.reading.chapter
    }

    pub fn contents(&self) -> Vec<ContentsEntry> {
        let Source::Book { book, .. } = &self.source else {
            return vec![];
        };
        book.toc_iterator()
            .into_iter()
            .flatten()
            .map(|entry| ContentsEntry {
                index: entry.index,
                title: entry.title.to_owned(),
                level: entry.level,
            })
            .collect()
    }

    // Resolve anchors only when clicked. Loading every chapter at open would
    // defeat the bounded chapter cache on illustrated EPUBs.
    pub fn navigate_contents(&mut self, config: &Configuration, index: usize) -> Result<()> {
        let Source::Book { book, .. } = &mut self.source else {
            anyhow::bail!("本书没有目录")
        };
        let target = book.toc_position(index).context("目录位置不可用")?;
        self.navigate(
            config,
            Location {
                chapter: target.chapter,
                line: target.line,
                offset: target.offset,
            },
        )
    }

    pub fn chapter(&self) -> Chapter {
        let (line, offset) = (self.reading.line, self.reading.position);
        Chapter {
            toc_index: match &self.source {
                Source::Book { book, .. } => Some(book.toc_index(line, offset)),
                Source::Text(_) => None,
            },
            title: self.title.clone(),
            heading: match &self.source {
                Source::Book { book, .. } => book.title(line, offset).map(str::to_owned),
                Source::Text(_) => None,
            },
            count: self.source.count(),
            location: Location {
                chapter: self.reading.chapter,
                line: self.reading.line,
                offset: self.reading.position,
            },
            window: locate(
                self.source.starts(),
                Position {
                    line: self.reading.line,
                    offset: self.reading.position,
                },
            ),
            windows: self.source.starts().len(),
        }
    }

    pub fn window(&self, index: usize) -> Result<Vec<Block>> {
        self.source.window(index)
    }

    pub fn image(&self, line: usize, offset: usize) -> Option<Vec<u8>> {
        let Source::Book { book, .. } = &self.source else {
            return None;
        };
        let image = book.lines().get(line)?.image_at(offset)?;
        book.embedded_image(&image.href)
    }

    pub fn font(&self, id: u16) -> Option<Vec<u8>> {
        let Source::Book { book, .. } = &self.source else {
            return None;
        };
        book.embedded_font(id)
    }

    pub fn navigate(&mut self, config: &Configuration, location: Location) -> Result<()> {
        let Location {
            chapter,
            line,
            offset,
        } = location;
        ensure!(chapter < self.source.count(), "章节不存在");
        let previous = self.reading.chapter;
        let mut next = self.reading.clone();
        if chapter != previous {
            next.chapter = self.source.goto(chapter)?;
        }
        let saved = self.source.clamp(Position { line, offset }).and_then(|at| {
            next.line = at.line;
            next.position = at.offset;
            config.save_reading(&mut next)
        });
        if let Err(e) = saved {
            if chapter != previous {
                self.source.goto(previous)?;
            }
            return Err(e);
        }
        self.reading = next;
        Ok(())
    }

    pub fn notes(&self, store: &AnnotationStore) -> Result<Vec<Note>> {
        Ok(store
            .list_for_book(&self.id)?
            .into_iter()
            .filter(|a| a.anchor.inner_book == self.reading.inner_book)
            .map(|a| Note {
                id: a.id,
                chapter: a.anchor.chapter,
                selection: Selection {
                    line: a.anchor.line,
                    start: a.anchor.start_char,
                    end_line: a.anchor.end_line,
                    end: a.anchor.end_char,
                },
                quote: a.anchor.quote().to_owned(),
                color: a.color.as_db_value(),
                note: a.note,
                tags: a.tags,
                starred: a.starred,
                pending: a.status == AnnotationStatus::Pending,
            })
            .collect())
    }

    pub fn annotate(
        &self,
        store: &mut AnnotationStore,
        selection: Selection,
        color: &str,
        note: Option<String>,
        tags: Vec<String>,
    ) -> Result<i64> {
        let color = AnnotationColor::from_db_value(color).context("高亮颜色无效")?;
        let anchor = match &self.source {
            Source::Text(text) => text.anchor(&selection)?,
            Source::Book { book, .. } => {
                let lines = book.lines();
                ensure!(
                    lines
                        .get(selection.end_line)
                        .is_some_and(|l| selection.end <= l.len()),
                    "选区超出正文"
                );
                Anchor::new(
                    self.reading.inner_book,
                    self.reading.chapter,
                    selection.line,
                    selection.start,
                    selection.end_line,
                    selection.end,
                    lines,
                )
                .context("请选择正文")?
            }
        };
        ensure!(!anchor.quote().trim().is_empty(), "选区没有文字");
        store.create(&self.id, NewAnnotation::new(anchor, color, note, tags))
    }

    pub fn annotation(&self, store: &AnnotationStore, id: i64) -> Result<Annotation> {
        store
            .find_for_book(&self.id, id)?
            .filter(|a| a.anchor.inner_book == self.reading.inner_book)
            .context("批注不存在")
    }

    pub fn markdown(&self, store: &AnnotationStore) -> Result<String> {
        Ok(export_book(
            &BookMetadata::new(&self.title, None::<String>),
            &store.list_for_book(&self.id)?,
            true,
        ))
    }

    pub fn index(&self, store: &AnnotationStore, library: &mut LibraryIndex) -> Result<usize> {
        self.background_index()?.run(store, library, true, |_| {})
    }
}
