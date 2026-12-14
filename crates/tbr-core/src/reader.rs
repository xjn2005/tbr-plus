//! UI-independent reading session. Positions always count Rust chars in source lines.
use std::path::Path;

use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};

use crate::annotations::{
    Anchor, Annotation, AnnotationColor, AnnotationStore, BookId, BookMetadata, NewAnnotation,
    export_book,
};
use crate::book::Book;
use crate::config::{Configuration, ReadingInfo};
use crate::container::{ContainerManager, load_book, load_container};
use crate::library::{LibraryIndex, collect_file_documents};

pub struct Reader {
    book: Box<dyn Book>,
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
pub struct Chapter {
    pub title: String,
    pub heading: Option<String>,
    pub count: usize,
    pub location: Location,
    pub lines: Vec<String>,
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
}

impl Reader {
    pub fn open(path: &Path, config: &Configuration, store: &mut AnnotationStore) -> Result<Self> {
        let path = path.canonicalize()?;
        ensure!(path.is_file(), "请选择书籍文件");
        let filename = path.to_str().context("文件名编码不受支持")?;
        let manager = ContainerManager::default();
        let mut container = load_container(&manager, filename)?;
        let (book, mut reading) = load_book(&manager, &mut container, config.reading(filename)?)?;
        let title = book
            .name()
            .unwrap_or_else(|| container.book_name(reading.inner_book))
            .to_owned();
        let id = BookId::from_file(&path, &title, None)?;
        store.upsert_book(&id, &title, None, filename)?;
        config.save_reading(&mut reading)?;
        Ok(Self {
            book,
            reading,
            id,
            title,
        })
    }

    pub fn current_chapter(&self) -> usize {
        self.reading.chapter
    }

    pub fn chapter(&self) -> Chapter {
        Chapter {
            title: self.title.clone(),
            heading: self.book.title(0, 0).map(str::to_owned),
            count: self.book.chapter_count(),
            location: Location {
                chapter: self.reading.chapter,
                line: self.reading.line,
                offset: self.reading.position,
            },
            lines: self.book.lines().iter().map(ToString::to_string).collect(),
        }
    }

    pub fn navigate(&mut self, config: &Configuration, location: Location) -> Result<()> {
        let Location {
            chapter,
            line,
            offset,
        } = location;
        ensure!(chapter < self.book.chapter_count(), "章节不存在");
        let previous = self.reading.chapter;
        if chapter != previous {
            self.book.goto_chapter(chapter)?.context("章节为空")?;
        }
        let mut next = self.reading.clone();
        next.chapter = self.book.current_chapter();
        next.line = line.min(self.book.lines().len().saturating_sub(1));
        next.position = offset.min(
            self.book
                .lines()
                .get(next.line)
                .context("章节为空")?
                .len()
                .saturating_sub(1),
        );
        if let Err(error) = config.save_reading(&mut next) {
            if chapter != previous {
                self.book.goto_chapter(previous)?;
            }
            return Err(error);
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
        let lines = self.book.lines();
        ensure!(
            lines
                .get(selection.end_line)
                .is_some_and(|l| selection.end <= l.len()),
            "选区超出正文"
        );
        let anchor = Anchor::new(
            self.reading.inner_book,
            self.reading.chapter,
            selection.line,
            selection.start,
            selection.end_line,
            selection.end,
            lines,
        )
        .context("请选择正文")?;
        ensure!(!anchor.quote().trim().is_empty(), "选区没有文字");
        store.create(&self.id, NewAnnotation::new(anchor, color, note, tags))
    }

    pub fn annotation(&self, store: &AnnotationStore, id: i64) -> Result<Annotation> {
        store
            .list_for_book(&self.id)?
            .into_iter()
            .find(|a| a.id == id && a.anchor.inner_book == self.reading.inner_book)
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
        let docs = collect_file_documents(
            Path::new(&self.reading.filename),
            &self.id,
            &self.title,
            &store.list_for_book(&self.id)?,
        )?;
        library.replace_book(&self.id, &docs)?;
        Ok(docs.len())
    }
}
