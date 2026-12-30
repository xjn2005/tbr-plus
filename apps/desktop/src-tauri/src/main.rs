#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    path::PathBuf,
    sync::{Mutex, mpsc},
    thread,
};
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_dialog::DialogExt;
use tbr_core::{
    annotations::{AnnotationStatus, AnnotationStore, NewAnnotation},
    config::{Configuration, ShelfBook, load_config},
    library::{LibraryIndex, SearchHit},
    reader::{
        Block, Chapter, ContentsEntry, IndexJob, Location, Note, PreparedBook, Reader, Selection,
    },
};

struct Desktop {
    config: Configuration,
    store: AnnotationStore,
    jobs: mpsc::Sender<(u32, IndexJob, bool)>,
    index: LibraryIndex,
    hits: Vec<(SearchHit, usize)>,
    active: Option<Reader>,
    initial: Option<PathBuf>,
    revision: u32,
}

#[derive(Serialize)]
struct Page {
    revision: u32,
    chapter: Chapter,
    notes: Vec<Note>,
    contents: Vec<ContentsEntry>,
}

#[derive(Serialize)]
struct Entry {
    key: usize,
    title: String,
    chapter: usize,
    text: String,
}

impl Desktop {
    fn new(app: AppHandle) -> Result<Self> {
        let (dir, cache) =
            if let Some(dir) = std::env::var_os("TBR_DATA_DIR").filter(|dir| !dir.is_empty()) {
                let dir = PathBuf::from(dir);
                let cache = dir.join("cache");
                (dir, cache)
            } else {
                (
                    dirs::config_dir()
                        .context("Configuration directory unavailable")?
                        .join("tbr-plus"),
                    dirs::cache_dir()
                        .context("Cache directory unavailable")?
                        .join("tbr-plus"),
                )
            };
        let (_, config) = load_config(None, dir.join("tbr.toml"), &dir, &cache)?;
        let db = dir.join("tbr-plus.sqlite");
        let index = LibraryIndex::open(&db)?;
        let worker_store = AnnotationStore::open(&db)?;
        let mut worker_index = LibraryIndex::open(&db)?;
        let (jobs, queue) = mpsc::channel::<(u32, IndexJob, bool)>();
        thread::Builder::new()
            .name("library-index".into())
            .spawn(move || {
                while let Ok(first) = queue.recv() {
                    // A burst of edits needs one read of the latest saved notes.
                    let mut pending = BTreeMap::new();
                    for (revision, job, force) in std::iter::once(first).chain(queue.try_iter()) {
                        let (_, rebuild) = pending.entry(revision).or_insert((job, false));
                        *rebuild |= force;
                    }
                    for (revision, (job, force)) in pending {
                        let notify = |percent: u8, error: Option<String>| {
                            let _ = app.emit("library-progress", (revision, percent, error));
                        };
                        notify(0, None);
                        let result =
                            job.run(&worker_store, &mut worker_index, force, |n| notify(n, None));
                        if let Err(error) = result {
                            notify(100, Some(error.to_string()));
                        }
                    }
                }
            })?;
        Ok(Self {
            config,
            jobs,
            store: AnnotationStore::open(&db)?,
            index,
            hits: Vec::new(),
            active: None,
            initial: std::env::args_os()
                .nth(1)
                .or_else(|| std::env::var_os("TBR_BOOK"))
                .map(PathBuf::from),
            revision: 0,
        })
    }

    // Book opening and annotation writes have already succeeded. Report any
    // scheduling failure separately so callers do not retry a saved edit.
    fn queue_index(&self, app: &AppHandle, reader: &Reader, revision: u32, force: bool) {
        let result = reader.background_index().and_then(|job| {
            self.jobs
                .send((revision, job, force))
                .map_err(|_| anyhow::anyhow!("索引服务已停止"))
        });
        if let Err(error) = result {
            let _ = app.emit("library-progress", (revision, 100, Some(error.to_string())));
        }
    }

    fn open(
        &mut self,
        app: &AppHandle,
        book: PreparedBook,
        location: Option<Location>,
    ) -> Result<Page> {
        let mut reader = book.open(&self.config, &mut self.store)?;
        if let Some(location) = location {
            reader.navigate(&self.config, location)?;
        }
        let notes = reader.notes(&self.store)?;
        let chapter = reader.chapter();
        let contents = reader.contents();
        self.queue_index(app, &reader, self.revision + 1, false);
        self.active = Some(reader);
        self.revision += 1;
        Ok(Page {
            revision: self.revision,
            chapter,
            notes,
            contents,
        })
    }

    fn reader(&self, revision: u32) -> Result<&Reader> {
        ensure!(self.revision == revision, "阅读位置已变更");
        self.active.as_ref().context("请先打开一本书")
    }
}

type Session<'a> = State<'a, Mutex<Desktop>>;
type Reply<T> = Result<T, String>;

fn access<T>(state: &Session<'_>, f: impl FnOnce(&mut Desktop) -> Result<T>) -> Reply<T> {
    let mut db = state.lock().map_err(|_| "阅读会话不可用")?;
    f(&mut db).map_err(|e| format!("{e:#}"))
}

#[tauri::command]
async fn recent(state: Session<'_>) -> Reply<Vec<ShelfBook>> {
    access(&state, |db| db.config.bookshelf())
}

#[tauri::command]
async fn read_cover(state: Session<'_>, key: i64) -> Reply<tauri::ipc::Response> {
    let path = access(&state, |db| {
        Ok(PathBuf::from(db.config.reading_by_id(key)?.filename))
    })?;
    let data = tauri::async_runtime::spawn_blocking(move || tbr_core::book::epub_cover(&path))
        .await
        .map_err(|e| e.to_string())?;
    Ok(tauri::ipc::Response::new(data.unwrap_or_default()))
}

#[tauri::command]
async fn set_favorite(state: Session<'_>, key: i64, favorite: bool) -> Reply<()> {
    access(&state, |db| db.config.set_favorite(key, favorite))
}

#[tauri::command]
async fn search(state: Session<'_>, query: String, revision: Option<u32>) -> Reply<Vec<Entry>> {
    access(&state, |db| {
        let book = revision
            .map(|id| db.reader(id))
            .transpose()?
            .map(Reader::book_id);
        let mut entries = Vec::new();
        db.hits = db
            .index
            .search_in(&query, 50, book)?
            .into_iter()
            .enumerate()
            .map(|(key, hit)| {
                let (offset, text) = hit.preview(&query);
                entries.push(Entry {
                    key,
                    title: hit.book_title.clone(),
                    chapter: hit.chapter_index,
                    text,
                });
                (hit, offset)
            })
            .collect();
        Ok(entries)
    })
}

// Only native file dialogs, local history and index hits can provide a path.
#[tauri::command]
async fn open_book(
    app: AppHandle,
    state: Session<'_>,
    source: String,
    index: usize,
) -> Reply<Option<Page>> {
    let (path, location) = match source.as_str() {
        "initial" => {
            let Some(path) = access(&state, |db| Ok(db.initial.take()))? else {
                return Ok(None);
            };
            (path, None)
        }
        "file" => {
            let Some(file) = app
                .dialog()
                .file()
                .add_filter(
                    "电子书",
                    &[
                        "epub", "txt", "md", "markdown", "html", "htm", "xhtml", "pdb", "updb",
                    ],
                )
                .blocking_pick_file()
            else {
                return Ok(None);
            };
            let path = file.into_path().map_err(|e| e.to_string())?;
            (path, None)
        }
        "recent" => access(&state, |db| {
            let record = db
                .config
                .reading_by_id(i64::try_from(index)?)
                .context("阅读记录已变更")?;
            Ok((PathBuf::from(&record.filename), None))
        })?,
        "search" => access(&state, |db| {
            let (hit, offset) = db.hits.get(index).context("请重新搜索")?;
            ensure!(hit.inner_book == 0, "桌面端暂不支持合订本的分册跳转");
            let path = hit.source_path.clone().context("没有可用的书籍路径")?;
            let target = Location {
                chapter: hit.chapter_index,
                line: hit.line,
                offset: *offset,
            };
            Ok((PathBuf::from(path), Some(target)))
        })?,
        _ => return Err("无效的书籍来源".into()),
    };
    // Scanning a large TXT must not hold the current reader's session lock.
    let book = tauri::async_runtime::spawn_blocking(move || PreparedBook::new(&path))
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| format!("{e:#}"))?;
    access(&state, |db| db.open(&app, book, location).map(Some))
}

#[tauri::command]
async fn navigate(
    state: Session<'_>,
    revision: u32,
    location: Location,
    save_only: bool,
) -> Reply<Option<Chapter>> {
    access(&state, |db| {
        let current = db.reader(revision)?;
        if save_only {
            ensure!(current.current_chapter() == location.chapter, "章节已变更");
        }
        let reader = db.active.as_mut().context("请先打开一本书")?;
        reader.navigate(&db.config, location)?;
        Ok((!save_only).then(|| reader.chapter()))
    })
}

#[tauri::command]
async fn go_contents(state: Session<'_>, revision: u32, index: usize) -> Reply<Chapter> {
    access(&state, |db| {
        db.reader(revision)?;
        let reader = db.active.as_mut().context("请先打开一本书")?;
        reader.navigate_contents(&db.config, index)?;
        Ok(reader.chapter())
    })
}

#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "snake_case")]
enum Change {
    Add {
        selection: Selection,
        color: String,
        note: Option<String>,
        tags: Vec<String>,
    },
    Edit {
        id: i64,
        note: Option<String>,
        tags: Vec<String>,
    },
    Pending {
        id: i64,
    },
    Star {
        id: i64,
    },
    Delete {
        id: i64,
    },
}

#[tauri::command]
async fn change_note(
    app: AppHandle,
    state: Session<'_>,
    revision: u32,
    chapter: usize,
    change: Change,
) -> Reply<Vec<Note>> {
    access(&state, |db| {
        ensure!(
            db.reader(revision)?.current_chapter() == chapter,
            "章节已变更"
        );
        let reader = db.active.as_ref().context("请先打开一本书")?;
        let reindex = matches!(
            change,
            Change::Add { .. } | Change::Edit { .. } | Change::Delete { .. }
        );
        match change {
            Change::Add {
                selection,
                color,
                note,
                tags,
            } => {
                reader.annotate(&mut db.store, selection, &color, note, tags)?;
            }
            Change::Edit { id, note, tags } => {
                let a = reader.annotation(&db.store, id)?;
                db.store.update(
                    id,
                    NewAnnotation::new(a.anchor, a.color, note, tags)
                        .starred(a.starred)
                        .status(a.status),
                )?;
            }
            Change::Pending { id } => {
                let a = reader.annotation(&db.store, id)?;
                db.store.set_status(
                    id,
                    if a.status == AnnotationStatus::Pending {
                        AnnotationStatus::Normal
                    } else {
                        AnnotationStatus::Pending
                    },
                )?;
            }
            Change::Star { id } => {
                let a = reader.annotation(&db.store, id)?;
                db.store.set_starred(id, !a.starred)?;
            }
            Change::Delete { id } => {
                reader.annotation(&db.store, id)?;
                db.store.delete(id)?;
            }
        }
        if reindex {
            db.queue_index(&app, reader, revision, false);
        }
        reader.notes(&db.store)
    })
}

#[tauri::command]
async fn index_book(app: AppHandle, state: Session<'_>, revision: u32) -> Reply<()> {
    access(&state, |db| {
        db.queue_index(&app, db.reader(revision)?, revision, true);
        Ok(())
    })
}

#[tauri::command]
async fn read_window(
    state: Session<'_>,
    revision: u32,
    chapter: usize,
    index: usize,
) -> Reply<Vec<Block>> {
    access(&state, |db| {
        let reader = db.reader(revision)?;
        ensure!(chapter == reader.current_chapter(), "章节已变更");
        reader.window(index)
    })
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum Asset {
    Image { line: usize, offset: usize },
    Font { id: u16 },
}

#[tauri::command]
async fn read_asset(
    state: Session<'_>,
    revision: u32,
    chapter: usize,
    asset: Asset,
) -> Reply<tauri::ipc::Response> {
    access(&state, |db| {
        let reader = db.reader(revision)?;
        ensure!(chapter == reader.current_chapter(), "章节已变更");
        let data = match asset {
            Asset::Image { line, offset } => reader.image(line, offset),
            Asset::Font { id } => reader.font(id),
        };
        Ok(tauri::ipc::Response::new(data.unwrap_or_default()))
    })
}

#[tauri::command]
async fn export_notes(app: AppHandle, state: Session<'_>, revision: u32) -> Reply<bool> {
    let text = access(&state, |db| db.reader(revision)?.markdown(&db.store))?;
    let Some(file) = app
        .dialog()
        .file()
        .add_filter("Markdown", &["md"])
        .set_file_name("摘录.md")
        .blocking_save_file()
    else {
        return Ok(false);
    };
    let path = file.into_path().map_err(|e| e.to_string())?;
    std::fs::write(path, text).map_err(|e| e.to_string())?;
    Ok(true)
}

fn main() -> Result<()> {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            app.manage(Mutex::new(Desktop::new(app.handle().clone())?));
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            read_window,
            read_asset,
            recent,
            read_cover,
            set_favorite,
            search,
            open_book,
            navigate,
            go_contents,
            change_note,
            index_book,
            export_notes
        ])
        .run(tauri::generate_context!())?;
    Ok(())
}
