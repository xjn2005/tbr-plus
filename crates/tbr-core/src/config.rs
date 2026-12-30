use std::fs;
use std::path::PathBuf;
use std::str::FromStr;
use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::Result;
use rusqlite::{Connection, OptionalExtension, Row};

use crate::list::Listable;
use serde_derive::{Deserialize, Serialize};

const HISTORY_ROWS: &str = "select row_id,
       filename,
       inner_book,
       chapter,
       line,
       position,
       custom_color,
       custom_font,
       strip_empty_lines,
       custom_style,
       font_size,
       ts
from history";

#[derive(Clone)]
pub struct ReadingInfo {
    row_id: i64,
    pub filename: String,
    pub inner_book: usize,
    pub chapter: usize,
    pub line: usize,
    pub position: usize,
    pub custom_color: bool,
    pub custom_font: bool,
    pub strip_empty_lines: bool,
    pub custom_style: Option<String>,
    pub font_size: u8,
}

impl ReadingInfo {
    #[inline]
    pub fn load_inner_book(&self, inner_book: usize) -> BookLoadingInfo<'_> {
        BookLoadingInfo::ChangeInnerBook(
            &self.filename,
            inner_book,
            self.row_id,
            self.custom_style.clone(),
            self.font_size,
        )
    }

    #[inline]
    fn now() -> u64 {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_secs()
    }
}

impl Listable for ReadingInfo {
    fn title(&self) -> &str {
        &self.filename
    }

    fn id(&self) -> usize {
        let rowid = self.row_id;
        if rowid < 0 { 0 } else { rowid as usize }
    }
}

#[allow(unused)]
pub enum BookLoadingInfo<'a> {
    NewReading(&'a str, usize, usize, u8),
    ChangeInnerBook(&'a str, usize, i64, Option<String>, u8),
    History(ReadingInfo),
    Reload(ReadingInfo),
}

impl<'a> BookLoadingInfo<'a> {
    #[inline]
    pub fn filename(&self) -> &str {
        match self {
            BookLoadingInfo::NewReading(filename, ..) => filename,
            BookLoadingInfo::ChangeInnerBook(filename, ..) => filename,
            BookLoadingInfo::History(reading) | BookLoadingInfo::Reload(reading) => {
                &reading.filename
            }
        }
    }

    #[inline]
    pub fn get(self) -> ReadingInfo {
        match self {
            BookLoadingInfo::NewReading(filename, inner_book, chapter, font_size) => ReadingInfo {
                row_id: 0,
                filename: filename.to_owned(),
                inner_book,
                chapter,
                line: 0,
                position: 0,
                custom_color: false,
                custom_font: false,
                strip_empty_lines: false,
                custom_style: None,
                font_size,
            },
            BookLoadingInfo::ChangeInnerBook(
                filename,
                inner_book,
                row_id,
                custom_style,
                font_size,
            ) => ReadingInfo {
                row_id,
                filename: filename.to_owned(),
                inner_book,
                chapter: 0,
                line: 0,
                position: 0,
                custom_color: false,
                custom_font: false,
                strip_empty_lines: false,
                custom_style: custom_style.clone(),
                font_size,
            },
            BookLoadingInfo::History(reading) | BookLoadingInfo::Reload(reading) => reading,
        }
    }

    #[inline]
    pub fn get_or_init<F>(self, f: F) -> ReadingInfo
    where
        F: FnOnce(&mut ReadingInfo),
    {
        match self {
            BookLoadingInfo::NewReading(filename, inner_book, chapter, font_size) => {
                let mut reading = ReadingInfo {
                    row_id: 0,
                    filename: filename.to_owned(),
                    inner_book,
                    chapter,
                    line: 0,
                    position: 0,
                    custom_color: false,
                    custom_font: false,
                    strip_empty_lines: false,
                    custom_style: None,
                    font_size,
                };
                f(&mut reading);
                reading
            }
            BookLoadingInfo::ChangeInnerBook(
                filename,
                inner_book,
                row_id,
                custom_style,
                font_size,
            ) => {
                let mut reading = ReadingInfo {
                    row_id,
                    filename: filename.to_owned(),
                    inner_book,
                    chapter: 0,
                    line: 0,
                    position: 0,
                    custom_color: false,
                    custom_font: false,
                    strip_empty_lines: false,
                    custom_style: custom_style.clone(),
                    font_size,
                };
                f(&mut reading);
                reading
            }
            BookLoadingInfo::History(reading) | BookLoadingInfo::Reload(reading) => reading,
        }
    }
}

#[derive(Serialize)]
pub struct ShelfBook {
    pub key: i64,
    pub title: String,
    pub chapter: usize,
    pub line: usize,
    pub favorite: bool,
}

pub struct Configuration {
    pub render_han: bool,
    pub dark_theme: bool,
    history: PathBuf,

    config_file: PathBuf,
    history_db: Connection,
    orig: RawConfig,
}

impl Configuration {
    pub fn save(&self) -> Result<()> {
        let raw_config = RawConfig {
            render_han: self.render_han,
            dark_theme: self.dark_theme,
            history: self.history.clone(),
        };
        if self.orig != raw_config {
            let text = match fs::read_to_string(&self.config_file) {
                Ok(text) => {
                    let mut latest: toml::Table = toml::from_str(&text)?;
                    if self.orig.render_han != self.render_han {
                        latest.insert("render_han".into(), self.render_han.into());
                    }
                    if self.orig.dark_theme != self.dark_theme {
                        latest.insert("dark_theme".into(), self.dark_theme.into());
                    }
                    toml::to_string(&latest)?
                }
                Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
                    toml::to_string(&raw_config)?
                }
                Err(err) => return Err(err.into()),
            };
            fs::write(&self.config_file, text)?;
        }
        Ok(())
    }

    fn map(row: &Row) -> rusqlite::Result<ReadingInfo> {
        Ok(ReadingInfo {
            row_id: row.get(0)?,
            filename: row.get(1)?,
            inner_book: row.get(2)?,
            chapter: row.get(3)?,
            line: row.get(4)?,
            position: row.get(5)?,
            custom_color: row.get(6)?,
            custom_font: row.get(7)?,
            strip_empty_lines: row.get(8)?,
            custom_style: row.get(9)?,
            font_size: row
                .get::<usize, Option<u8>>(10)?
                .unwrap_or(default_font_size()),
        })
    }

    pub fn history(
        &self,
        current: Option<&String>,
        filter_pattern: Option<&String>,
    ) -> Result<Vec<ReadingInfo>> {
        query(&self.history_db, 20, current, filter_pattern)
    }

    pub fn bookshelf(&self) -> Result<Vec<ShelfBook>> {
        let mut stmt = self.history_db.prepare(
            "select h.row_id, h.filename, h.chapter, h.line, f.row_id is not null
             from history h left join favorite_books f using(row_id)
             order by h.ts desc, h.row_id desc",
        )?;
        let mut rows = stmt.query([])?;
        let mut books = Vec::new();
        while let Some(row) = rows.next()? {
            let filename: String = row.get(1)?;
            if std::path::Path::new(&filename).is_file() {
                books.push(ShelfBook {
                    key: row.get(0)?,
                    title: crate::container::title_for_filename(&filename).to_owned(),
                    chapter: row.get(2)?,
                    line: row.get(3)?,
                    favorite: row.get(4)?,
                });
            }
        }
        Ok(books)
    }

    pub fn set_favorite(&self, key: i64, favorite: bool) -> Result<()> {
        let sql = if favorite {
            "insert or ignore into favorite_books select row_id from history where row_id = ?"
        } else {
            "delete from favorite_books where row_id = ?"
        };
        self.history_db.execute(sql, [key])?;
        Ok(())
    }

    pub fn reading<'a>(&self, filename: &'a str) -> Result<BookLoadingInfo<'a>> {
        let row = self
            .history_db
            .query_row(
                &format!("{HISTORY_ROWS} where filename = ?"),
                [filename],
                Self::map,
            )
            .optional()?;
        Ok(match row {
            Some(info) => BookLoadingInfo::History(info),
            None => BookLoadingInfo::NewReading(filename, 0, 0, default_font_size()),
        })
    }

    pub fn reading_by_id(&self, row_id: i64) -> Result<ReadingInfo> {
        Ok(self.history_db.query_row(
            &format!("{HISTORY_ROWS} where row_id = ?"),
            [row_id],
            Self::map,
        )?)
    }

    pub fn save_reading(&self, reading: &mut ReadingInfo) -> Result<()> {
        let ts = ReadingInfo::now();
        if reading.row_id == 0 {
            self.history_db.execute(
                "
insert into history (filename, inner_book, chapter, line, position,
                     custom_color, custom_font, strip_empty_lines,
                     custom_style, font_size, ts)
values (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
",
                (
                    &reading.filename,
                    reading.inner_book,
                    reading.chapter,
                    reading.line,
                    reading.position,
                    reading.custom_color,
                    reading.custom_font,
                    reading.strip_empty_lines,
                    &reading.custom_style,
                    reading.font_size,
                    ts,
                ),
            )?;
            reading.row_id = self.history_db.last_insert_rowid();
        } else {
            self.history_db.execute(
                "
update history
set filename          = ?,
    inner_book        = ?,
    chapter           = ?,
    line              = ?,
    position          = ?,
    custom_color      = ?,
    custom_font       = ?,
    strip_empty_lines = ?,
    custom_style      = ?,
    font_size         = ?,
    ts                = ?
where row_id = ?
",
                (
                    &reading.filename,
                    reading.inner_book,
                    reading.chapter,
                    reading.line,
                    reading.position,
                    reading.custom_color,
                    reading.custom_font,
                    reading.strip_empty_lines,
                    &reading.custom_style,
                    reading.font_size,
                    ts,
                    reading.row_id,
                ),
            )?;
        }
        Ok(())
    }
}

pub fn load_config(
    filename: Option<String>,
    config_file: PathBuf,
    config_dir: &PathBuf,
    cache_dir: &PathBuf,
) -> Result<(Option<String>, Configuration)> {
    let (current, configuration) = if config_file.as_path().is_file() {
        let string = fs::read_to_string(&config_file)?;
        let raw_config: RawConfig = toml::from_str(&string)?;
        let mut current = if let Some(filename) = &filename {
            file_path(filename)
        } else {
            None
        };
        let history_db = load_history_db(&raw_config.history)?;
        if current.is_none()
            && let Some(latest_reading) = query(&history_db, 1, None, None)?.pop()
        {
            current = Some(latest_reading.filename);
        }
        let orig = raw_config.clone();
        let configuration = Configuration {
            render_han: raw_config.render_han,
            dark_theme: raw_config.dark_theme,
            history: raw_config.history,
            config_file,
            history_db,
            orig,
        };
        (current, configuration)
    } else {
        fs::create_dir_all(config_dir)?;
        fs::create_dir_all(cache_dir)?;
        let current = filename.and_then(|filename| file_path(&filename));
        let history = config_dir.join("history.sqlite");
        let history_db = load_history_db(&history)?;
        let orig = RawConfig {
            render_han: false,
            dark_theme: false,
            history: history.clone(),
        };
        let text = toml::to_string(&orig)?;
        fs::write(&config_file, text)?;
        (
            current,
            Configuration {
                render_han: false,
                dark_theme: false,
                history,
                config_file,
                history_db,
                orig,
            },
        )
    };
    Ok((current, configuration))
}

fn file_path(filename: &str) -> Option<String> {
    let filepath = PathBuf::from(filename);
    if !filepath.exists() {
        return None;
    }
    if let Ok(filepath) = fs::canonicalize(filepath) {
        let filename = filepath.as_os_str().to_str().unwrap().to_string();
        Some(filename)
    } else {
        None
    }
}

#[inline]
fn default_font_size() -> u8 {
    20
}

const CURRENT_DB_VERSION: u16 = 2;

#[inline]
fn load_history_db(path: &PathBuf) -> Result<Connection> {
    let connection = if !path.exists() {
        // init db
        let conn = Connection::open(path)?;
        conn.execute(
            "
create table info ( version integer )
			",
            (),
        )?;
        conn.execute(
            "insert into info (version) values (?)",
            [CURRENT_DB_VERSION],
        )?;
        conn.execute(
            "
create table history
(
    row_id            integer primary key,
    filename          varchar,
    inner_book        unsigned big int,
    chapter           unsigned big int,
    line              unsigned big int,
    position          unsigned big int,
    custom_color      unsigned big int,
    custom_font       unsigned big int,
    strip_empty_lines unsigned big int,
    custom_style      varchar,
    font_size         unsigned big int,
    ts                unsigned big int,
    unique (filename)
)",
            (),
        )?;
        conn
    } else {
        let connection = Connection::open(path)?;
        upgrade_db(&connection)?;
        connection
    };
    connection.execute_batch(
        "pragma foreign_keys = on;
         create table if not exists favorite_books (
             row_id integer primary key references history(row_id) on delete cascade
         );",
    )?;
    Ok(connection)
}

#[inline]
fn upgrade_db(connection: &Connection) -> Result<()> {
    let mut stmt = connection.prepare("select version from info")?;
    let mut rows = stmt.query([])?;
    let row = rows.next()?;
    let version: u64 = if let Some(row) = row { row.get(0)? } else { 0 };
    if version == 0 {
        connection.execute("alter table history add custom_style varchar", [])?;
        connection.execute("insert into info (version) values (1)", [])?;
    }
    if version < 2 {
        connection.execute("alter table history add font_size unsigned big int", [])?;
        connection.execute("update info set version = 2", [])?;
    }
    Ok(())
}

fn query(
    conn: &Connection,
    limit: usize,
    exclude: Option<&String>,
    filter_pattern: Option<&String>,
) -> Result<Vec<ReadingInfo>> {
    let mut stmt = conn.prepare(&format!("{HISTORY_ROWS} order by ts desc, row_id desc"))?;
    let iter = stmt.query_map([], Configuration::map)?;
    let mut list = vec![];
    for info in iter {
        let info = info?;
        let path = PathBuf::from_str(&info.filename)?;
        if !path.exists() {
            continue;
        }
        let filename = &info.filename;
        if let Some(exclude) = exclude
            && exclude == filename
        {
            continue;
        }
        if let Some(pattern) = filter_pattern
            && match_filename(filename, pattern).is_none()
        {
            continue;
        }
        list.push(info);
        if list.len() >= limit {
            break;
        }
    }
    Ok(list)
}

pub fn match_filename(filename: &str, pattern: &str) -> Option<Vec<usize>> {
    let mut vec = vec![];
    let mut name_iter = filename.chars();
    let mut fi = 0;
    for pc in pattern.chars() {
        let pc = pc.to_ascii_lowercase();
        loop {
            let fc = name_iter.next()?.to_ascii_lowercase();
            if fc == pc {
                vec.push(fi);
                fi += 1;
                break;
            }
            fi += 1;
        }
    }
    Some(vec)
}

#[derive(Serialize, Deserialize, Clone, PartialEq)]
pub struct RawConfig {
    pub render_han: bool,
    pub dark_theme: bool,
    history: PathBuf,
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::time::{SystemTime, UNIX_EPOCH};

    use super::load_config;

    #[test]
    fn terminal_save_preserves_desktop_settings() {
        let dir = std::env::temp_dir();
        let timestamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path = dir.join(format!("tbr-plus-config-{timestamp}.toml"));
        let original = "\
render_han = false
dark_theme = false
history = ':memory:'

[gui]
default_font_size = 28
dictionaries = [{ enabled = true, path = 'dictionary.ifo' }]
";
        fs::write(&path, original).unwrap();
        let (_, mut configuration) = load_config(None, path.clone(), &dir, &dir).unwrap();
        let latest = original
            .replace("default_font_size = 28", "default_font_size = 34")
            .replace("render_han = false", "render_han = true");
        fs::write(&path, &latest).unwrap();
        configuration.dark_theme = true;
        configuration.save().unwrap();
        let saved = fs::read_to_string(&path).unwrap();
        fs::remove_file(path).unwrap();

        let latest: toml::Table = toml::from_str(&latest).unwrap();
        let saved: toml::Table = toml::from_str(&saved).unwrap();
        assert_eq!(saved["dark_theme"].as_bool(), Some(true));
        assert_eq!(saved.get("gui"), latest.get("gui"));
        assert_eq!(saved["render_han"].as_bool(), Some(true));
    }
}
