#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use std::{
    path::{Path, PathBuf},
    sync::Mutex,
};
use tauri::{AppHandle, State};
use tauri_plugin_dialog::DialogExt;
use tbr_core::{
    annotations::{AnnotationStore, NewAnnotation},
    config::{Configuration, load_config},
    container::title_for_filename,
    library::{LibraryIndex, SearchHit},
    list::Listable,
    reader::{Chapter, Location, Note, Reader, Selection},
};

struct Desktop {
    config: Configuration,
    store: AnnotationStore,
    index: LibraryIndex,
    hits: Vec<SearchHit>,
    active: Option<Reader>,
    initial: Option<PathBuf>,
    revision: u32,
}

#[derive(Serialize)]
struct Page {
    revision: u32,
    chapter: Chapter,
    notes: Vec<Note>,
}

#[derive(Serialize)]
struct Entry {
    key: usize,
    title: String,
    chapter: usize,
    text: Option<String>,
}

impl Desktop {
    fn new() -> Result<Self> {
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
        Ok(Self {
            config,
            store: AnnotationStore::open(&db)?,
            index: LibraryIndex::open(&db)?,
            hits: Vec::new(),
            active: None,
            initial: std::env::args_os()
                .nth(1)
                .or_else(|| std::env::var_os("TBR_BOOK"))
                .map(PathBuf::from),
            revision: 0,
        })
    }

    fn open(&mut self, path: &Path, location: Option<Location>) -> Result<Page> {
        let mut reader = Reader::open(path, &self.config, &mut self.store)?;
        if let Some(location) = location {
            reader.navigate(&self.config, location)?;
        }
        let notes = reader.notes(&self.store)?;
        let chapter = reader.chapter();
        self.active = Some(reader);
        self.revision += 1;
        Ok(Page {
            revision: self.revision,
            chapter,
            notes,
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
async fn recent(state: Session<'_>) -> Reply<Vec<Entry>> {
    access(&state, |db| {
        Ok(db
            .config
            .history(None, None)?
            .iter()
            .map(|r| Entry {
                key: r.id(),
                title: title_for_filename(&r.filename).to_owned(),
                chapter: r.chapter,
                text: None,
            })
            .collect())
    })
}

#[tauri::command]
async fn search(state: Session<'_>, query: String) -> Reply<Vec<Entry>> {
    access(&state, |db| {
        db.hits = db.index.search(&query, 50)?;
        Ok(db
            .hits
            .iter()
            .enumerate()
            .map(|(key, hit)| Entry {
                key,
                title: hit.book_title.clone(),
                chapter: hit.chapter_index,
                text: Some(hit.body.chars().take(140).collect()),
            })
            .collect())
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
    match source.as_str() {
        "initial" => access(&state, |db| {
            db.initial
                .take()
                .map(|path| db.open(&path, None))
                .transpose()
        }),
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
            access(&state, |db| db.open(&path, None).map(Some))
        }
        "recent" => access(&state, |db| {
            let records = db.config.history(None, None)?;
            let record = records
                .iter()
                .find(|r| r.id() == index)
                .context("阅读记录已变更")?;
            db.open(Path::new(&record.filename), None).map(Some)
        }),
        "search" => access(&state, |db| {
            let hit = db.hits.get(index).context("请重新搜索")?;
            ensure!(hit.inner_book == 0, "请在 GTK 版中打开合订本");
            let path = hit.source_path.clone().context("没有可用的书籍路径")?;
            let target = Location {
                chapter: hit.chapter_index,
                line: hit.line,
                offset: 0,
            };
            db.open(Path::new(&path), Some(target)).map(Some)
        }),
        _ => Err("无效的书籍来源".into()),
    }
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
    Star {
        id: i64,
    },
    Delete {
        id: i64,
    },
}

#[tauri::command]
async fn change_note(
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
            Change::Star { id } => {
                let a = reader.annotation(&db.store, id)?;
                db.store.set_starred(id, !a.starred)?;
            }
            Change::Delete { id } => {
                reader.annotation(&db.store, id)?;
                db.store.delete(id)?;
            }
        }
        reader.notes(&db.store)
    })
}

#[tauri::command]
async fn index_book(state: Session<'_>, revision: u32) -> Reply<usize> {
    access(&state, |db| {
        db.reader(revision)?;
        db.active
            .as_ref()
            .context("请先打开一本书")?
            .index(&db.store, &mut db.index)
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
        .manage(Mutex::new(Desktop::new()?))
        .invoke_handler(tauri::generate_handler![
            recent,
            search,
            open_book,
            navigate,
            change_note,
            index_book,
            export_notes
        ])
        .run(tauri::generate_context!())?;
    Ok(())
}
