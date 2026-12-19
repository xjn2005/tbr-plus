use super::*;
use crate::config::BookLoadingInfo;
use crate::library::LibraryDocument;
use sha2::{Digest, Sha256};

/// A worker can read this source without owning the reader or its history.
pub struct IndexJob {
    text: Option<Text>,
    path: String,
    id: BookId,
    title: String,
    inner: usize,
}

impl Reader {
    pub fn background_index(&self) -> Result<IndexJob> {
        Ok(IndexJob {
            text: match &self.source {
                Source::Text(text) => Some(text.fork()?),
                _ => None,
            },
            path: self.reading.filename.clone(),
            id: self.id.clone(),
            title: self.title.clone(),
            inner: self.reading.inner_book,
        })
    }
}

impl IndexJob {
    fn stamp(annotations: &[Annotation]) -> Vec<u8> {
        let mut hash = Sha256::new();
        for a in annotations {
            for value in [
                a.anchor.inner_book,
                a.anchor.chapter,
                a.anchor.line,
                a.anchor.start_char,
                a.anchor.end_line,
                a.anchor.end_char,
                a.tags.len(),
            ] {
                hash.update((value as u64).to_le_bytes());
            }
            for field in std::iter::once(a.note.as_deref().unwrap_or(""))
                .chain(a.tags.iter().map(String::as_str))
            {
                hash.update((field.len() as u64).to_le_bytes());
                hash.update(field.as_bytes());
            }
        }
        hash.finalize().to_vec()
    }

    pub fn run(
        self,
        store: &AnnotationStore,
        library: &mut LibraryIndex,
        force: bool,
        mut progress: impl FnMut(u8),
    ) -> Result<usize> {
        let annotations = store.list_for_book(&self.id)?;
        let stamp = Self::stamp(&annotations);
        if !force && let Some(old) = library.completed(&self.id, &self.path)? {
            if stamp == old {
                progress(100);
                return Ok(0);
            }
            let changed = library.update_notes(&self.id, &annotations)?;
            library.finish(&self.id, &self.path, &stamp)?;
            progress(100);
            return Ok(changed);
        }
        let mut source = if let Some(text) = self.text {
            Source::Text(text)
        } else {
            let manager = ContainerManager::default();
            let mut container = load_container(&manager, &self.path)?;
            let (book, _) = load_book(
                &manager,
                &mut container,
                BookLoadingInfo::NewReading(&self.path, self.inner, 0, 20),
            )?;
            Source::book(book)
        };
        library.begin_book(&self.id, &self.path)?;
        let count = source.count();
        let mut total = 0;
        let mut percent = 0;
        for chapter in 0..count {
            if chapter > 0 && source.goto(chapter)? != chapter {
                continue;
            }
            let windows = source.starts().len();
            for i in 0..windows {
                let mut documents = vec![];
                for row in source.window(i)? {
                    if row.text.trim().is_empty() {
                        continue;
                    }
                    documents.push((
                        LibraryDocument {
                            book_id: self.id.clone(),
                            book_title: self.title.clone(),
                            source_path: self.path.clone(),
                            chapter: format!("第 {} 章", chapter + 1),
                            inner_book: self.inner,
                            chapter_index: chapter,
                            line: row.line,
                            body: row.text,
                            note: None,
                            tags: Vec::new(),
                        },
                        row.offset,
                    ));
                }
                total += documents.len();
                library.append(&documents)?;
                let next = ((chapter * 99 + (i + 1) * 99 / windows) / count) as u8;
                if next != percent {
                    progress(next);
                    percent = next;
                }
            }
        }
        library.update_notes(&self.id, &annotations)?;
        library.finish(&self.id, &self.path, &stamp)?;
        progress(100);
        Ok(total)
    }
}
