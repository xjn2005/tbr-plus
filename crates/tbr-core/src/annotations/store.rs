use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::{Result, bail};
use rusqlite::{Connection, OptionalExtension, Transaction, TransactionBehavior, params};

use super::anchor::Anchor;
use super::model::{Annotation, AnnotationColor, AnnotationStatus, BookId, NewAnnotation};

const DATABASE_VERSION: i64 = 3;

pub struct AnnotationStore {
    connection: Connection,
}

impl AnnotationStore {
    pub fn open(path: &Path) -> Result<Self> {
        let mut connection = Connection::open(path)?;
        connection.execute_batch("pragma foreign_keys = on;")?;
        let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
        transaction.execute_batch(
            "
create table if not exists info (version integer not null);
create table if not exists books (
    book_id blob primary key,
    title text not null,
    author text,
    last_path text not null,
    created_at integer not null,
    updated_at integer not null
);
create table if not exists text_origins (
    book_id blob primary key references books(book_id) on delete cascade,
    original_title text not null
);
create table if not exists annotations (
    annotation_id integer primary key,
    book_id blob not null references books(book_id) on delete cascade,
    inner_book integer not null,
    chapter integer not null,
    line integer not null,
    start_char integer not null,
    end_line integer not null,
    end_char integer not null,
    quote text not null,
    prefix text not null,
    suffix text not null,
    color text not null,
    note text,
    starred integer not null default 0,
    status text not null default 'normal',
    created_at integer not null,
    updated_at integer not null
);
create table if not exists tags (
    tag_id integer primary key,
    name text not null unique
);
create table if not exists annotation_tags (
    annotation_id integer not null references annotations(annotation_id) on delete cascade,
    tag_id integer not null references tags(tag_id) on delete cascade,
    primary key (annotation_id, tag_id)
);
create index if not exists annotations_by_location
on annotations(book_id, inner_book, chapter, line);
",
        )?;
        let version: Option<i64> = transaction
            .query_row("select version from info limit 1", [], |row| row.get(0))
            .optional()?;
        match version {
            None => {
                transaction.execute("insert into info (version) values (?)", [DATABASE_VERSION])?;
            }
            Some(version @ (1 | 2)) => {
                // Older migrations could add a column before recording the new version.
                let has_column = |name: &str| {
                    transaction.query_row(
                        "select exists(select 1 from pragma_table_info('annotations') where name = ?)",
                        [name],
                        |row| row.get::<_, bool>(0),
                    )
                };
                if version == 1 {
                    if !has_column("end_line")? {
                        transaction.execute(
                            "alter table annotations add column end_line integer not null default 0",
                            [],
                        )?;
                    }
                    transaction.execute(
                        "update annotations set end_line = line where end_line = 0",
                        [],
                    )?;
                }
                if !has_column("starred")? {
                    transaction.execute(
                        "alter table annotations add column starred integer not null default 0",
                        [],
                    )?;
                }
                if !has_column("status")? {
                    transaction.execute(
                        "alter table annotations add column status text not null default 'normal'",
                        [],
                    )?;
                }
                transaction.execute("update info set version = ?", [DATABASE_VERSION])?;
            }
            Some(DATABASE_VERSION) => {}
            Some(version) => bail!("Unsupported annotation database version: {version}"),
        }
        transaction.commit()?;
        Ok(Self { connection })
    }

    /// Legacy TXT IDs include the filename. Reuse the already scanned bytes
    /// to test the original title without rereading this file or old paths.
    pub(crate) fn text_identity(
        &self,
        hash: sha2::Sha256,
        title: &str,
        path: &str,
    ) -> Result<(BookId, Option<String>)> {
        let current = BookId::finish_hash(hash.clone(), title, None);
        let mut statement = self.connection.prepare(
            "select b.book_id, coalesce(t.original_title, b.title), b.last_path
             from books b left join text_origins t using(book_id)
             where b.last_path like '%.txt' and b.author is null
             order by b.last_path = ?1 desc, b.book_id = ?2 desc",
        )?;
        let mut rows = statement.query(params![path, current.as_bytes().as_slice()])?;
        let mut found = None;
        while let Some(row) = rows.next()? {
            let original: String = row.get(1)?;
            let id = BookId::finish_hash(hash.clone(), &original, None);
            if id.as_bytes().as_slice() != row.get::<_, Vec<u8>>(0)? {
                continue;
            }
            let previous: String = row.get(2)?;
            if previous == path {
                return Ok((id, None));
            }
            if !matches!(Path::new(&previous).try_exists(), Ok(false)) {
                continue;
            }
            if found.is_some() {
                return Ok((current, None));
            }
            found = Some((id, previous, original));
        }
        if let Some((id, previous, original)) = found {
            self.connection.execute(
                "insert or ignore into text_origins values(?,?)",
                params![id.as_bytes().as_slice(), original],
            )?;
            Ok((id, Some(previous)))
        } else {
            Ok((current, None))
        }
    }

    pub fn upsert_book(
        &mut self,
        book_id: &BookId,
        title: &str,
        author: Option<&str>,
        path: &str,
    ) -> Result<()> {
        let now = timestamp();
        self.connection.execute(
            "
insert into books (book_id, title, author, last_path, created_at, updated_at)
values (?, ?, ?, ?, ?, ?)
on conflict(book_id) do update set
    title = excluded.title,
    author = excluded.author,
    last_path = excluded.last_path,
    updated_at = excluded.updated_at
",
            params![book_id.as_bytes().as_slice(), title, author, path, now, now],
        )?;
        Ok(())
    }

    pub fn create(&mut self, book_id: &BookId, annotation: NewAnnotation) -> Result<i64> {
        let now = timestamp();
        let transaction = self.connection.transaction()?;
        transaction.execute(
            "
insert into annotations (
    book_id, inner_book, chapter, line, start_char, end_line, end_char,
    quote, prefix, suffix, color, note, starred, status, created_at, updated_at
) values (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
",
            params![
                book_id.as_bytes().as_slice(),
                annotation.anchor.inner_book as i64,
                annotation.anchor.chapter as i64,
                annotation.anchor.line as i64,
                annotation.anchor.start_char as i64,
                annotation.anchor.end_line as i64,
                annotation.anchor.end_char as i64,
                annotation.anchor.quote(),
                annotation.anchor.prefix(),
                annotation.anchor.suffix(),
                annotation.color.as_db_value(),
                annotation.note,
                annotation.starred as i64,
                annotation.status.as_db_value(),
                now,
                now,
            ],
        )?;
        let annotation_id = transaction.last_insert_rowid();
        store_tags(&transaction, annotation_id, &annotation.tags)?;
        transaction.commit()?;
        Ok(annotation_id)
    }

    pub fn update(&mut self, annotation_id: i64, annotation: NewAnnotation) -> Result<()> {
        let transaction = self.connection.transaction()?;
        let updated = transaction.execute(
            "
update annotations set
    inner_book = ?, chapter = ?, line = ?, start_char = ?, end_line = ?, end_char = ?,
    quote = ?, prefix = ?, suffix = ?, color = ?, note = ?, starred = ?, status = ?, updated_at = ?
where annotation_id = ?
",
            params![
                annotation.anchor.inner_book as i64,
                annotation.anchor.chapter as i64,
                annotation.anchor.line as i64,
                annotation.anchor.start_char as i64,
                annotation.anchor.end_line as i64,
                annotation.anchor.end_char as i64,
                annotation.anchor.quote(),
                annotation.anchor.prefix(),
                annotation.anchor.suffix(),
                annotation.color.as_db_value(),
                annotation.note,
                annotation.starred as i64,
                annotation.status.as_db_value(),
                timestamp(),
                annotation_id,
            ],
        )?;
        if updated != 1 {
            bail!("Annotation {annotation_id} does not exist");
        }
        transaction.execute(
            "delete from annotation_tags where annotation_id = ?",
            [annotation_id],
        )?;
        store_tags(&transaction, annotation_id, &annotation.tags)?;
        transaction.commit()?;
        Ok(())
    }

    pub fn delete(&mut self, annotation_id: i64) -> Result<()> {
        let deleted = self.connection.execute(
            "delete from annotations where annotation_id = ?",
            [annotation_id],
        )?;
        if deleted != 1 {
            bail!("Annotation {annotation_id} does not exist");
        }
        Ok(())
    }

    pub fn set_starred(&mut self, annotation_id: i64, starred: bool) -> Result<()> {
        self.update_flag("starred", annotation_id, starred as i64)
    }

    pub fn set_status(&mut self, annotation_id: i64, status: AnnotationStatus) -> Result<()> {
        let updated = self.connection.execute(
            "update annotations set status = ?, updated_at = ? where annotation_id = ?",
            params![status.as_db_value(), timestamp(), annotation_id],
        )?;
        if updated != 1 {
            bail!("Annotation {annotation_id} does not exist");
        }
        Ok(())
    }

    pub fn list_for_book(&self, book_id: &BookId) -> Result<Vec<Annotation>> {
        self.list(book_id, None)
    }

    pub(crate) fn find_for_book(&self, book_id: &BookId, id: i64) -> Result<Option<Annotation>> {
        Ok(self.list(book_id, Some(id))?.pop())
    }

    fn list(&self, book_id: &BookId, id: Option<i64>) -> Result<Vec<Annotation>> {
        let filter = if id.is_some() {
            "and annotations.annotation_id = ?2"
        } else {
            ""
        };
        let query = format!(
            "
select annotations.annotation_id, inner_book, chapter, line, start_char, end_line, end_char,
       quote, prefix, suffix, color, note, starred, status, created_at, tags.name
from annotations
left join annotation_tags on annotation_tags.annotation_id = annotations.annotation_id
left join tags on tags.tag_id = annotation_tags.tag_id
where book_id = ?1 {filter}
order by created_at, annotations.annotation_id, tags.name"
        );
        let mut statement = self.connection.prepare(&query)?;
        let book = book_id.as_bytes().as_slice();
        let mut rows = if let Some(id) = id {
            statement.query(params![book, id])?
        } else {
            statement.query([book])?
        };
        let mut annotations = Vec::<Annotation>::new();
        while let Some(row) = rows.next()? {
            let id: i64 = row.get(0)?;
            if annotations.last().is_none_or(|last| last.id != id) {
                let color: String = row.get(10)?;
                let color =
                    AnnotationColor::from_db_value(&color).ok_or(rusqlite::Error::InvalidQuery)?;
                let status: String = row.get(13)?;
                let status = AnnotationStatus::from_db_value(&status)
                    .ok_or(rusqlite::Error::InvalidQuery)?;
                annotations.push(Annotation {
                    id,
                    anchor: Anchor::from_parts(
                        row.get::<_, i64>(1)? as usize,
                        row.get::<_, i64>(2)? as usize,
                        row.get::<_, i64>(3)? as usize,
                        row.get::<_, i64>(4)? as usize,
                        row.get::<_, i64>(5)? as usize,
                        row.get::<_, i64>(6)? as usize,
                        row.get(7)?,
                        row.get(8)?,
                        row.get(9)?,
                    ),
                    color,
                    note: row.get(11)?,
                    tags: vec![],
                    starred: row.get::<_, i64>(12)? != 0,
                    status,
                    created_at: row.get(14)?,
                });
            }
            if let Some(tag) = row.get::<_, Option<String>>(15)?
                && let Some(last) = annotations.last_mut()
            {
                last.tags.push(tag);
            }
        }
        Ok(annotations)
    }

    fn update_flag(&mut self, column: &str, annotation_id: i64, value: i64) -> Result<()> {
        let query =
            format!("update annotations set {column} = ?, updated_at = ? where annotation_id = ?");
        let updated = self
            .connection
            .execute(&query, params![value, timestamp(), annotation_id])?;
        if updated != 1 {
            bail!("Annotation {annotation_id} does not exist");
        }
        Ok(())
    }
}

fn store_tags(transaction: &Transaction, annotation_id: i64, tags: &[String]) -> Result<()> {
    for tag in tags {
        transaction.execute(
            "insert into tags (name) values (?) on conflict(name) do nothing",
            [tag],
        )?;
        let tag_id: i64 =
            transaction.query_row("select tag_id from tags where name = ?", [tag], |row| {
                row.get(0)
            })?;
        transaction.execute(
            "insert into annotation_tags (annotation_id, tag_id) values (?, ?)",
            [annotation_id, tag_id],
        )?;
    }
    Ok(())
}

fn timestamp() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64
}

#[cfg(test)]
mod tests {
    use std::time::{SystemTime, UNIX_EPOCH};

    use rusqlite::Connection;

    use crate::annotations::anchor::Anchor;
    use crate::annotations::model::{AnnotationColor, AnnotationStatus, BookId, NewAnnotation};
    use crate::book::Line;

    use super::{Annotation, AnnotationStore};

    fn read_legacy_annotation(version: i64, partial_migration: &str) -> Annotation {
        let path = std::env::temp_dir().join(format!(
            "tbr-plus-annotations-v{version}-{}.sqlite",
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos(),
        ));
        let book_id = BookId::from_content(b"legacy", "Legacy Book", None);
        {
            let connection = Connection::open(&path).unwrap();
            connection
                .execute_batch(
                    "create table info (version integer not null);
                     create table books (
                         book_id blob primary key,
                         title text not null,
                         author text,
                         last_path text not null,
                         created_at integer not null,
                         updated_at integer not null
                     );
                     create table annotations (
                         annotation_id integer primary key,
                         book_id blob not null references books(book_id) on delete cascade,
                         inner_book integer not null,
                         chapter integer not null,
                         line integer not null,
                         start_char integer not null,
                         end_char integer not null,
                         quote text not null,
                         prefix text not null,
                         suffix text not null,
                         color text not null,
                         note text,
                         created_at integer not null,
                         updated_at integer not null
                     );",
                )
                .unwrap();
            connection
                .execute("insert into info (version) values (?)", [version])
                .unwrap();
            connection
                .execute(
                    "insert into books values (?, 'Legacy Book', null, 'legacy.txt', 1, 1)",
                    [book_id.as_bytes().as_slice()],
                )
                .unwrap();
            connection
                .execute(
                    "insert into annotations values (1, ?, 0, 0, 7, 0, 5, 'quote', '', '', 'yellow', 'saved note', 1, 1)",
                    [book_id.as_bytes().as_slice()],
                )
                .unwrap();
            connection.execute_batch(partial_migration).unwrap();
        }
        let result = AnnotationStore::open(&path).and_then(|store| store.list_for_book(&book_id));
        std::fs::remove_file(path).unwrap();
        let mut annotations = result.unwrap();
        assert_eq!(annotations.len(), 1);
        annotations.pop().unwrap()
    }

    #[test]
    fn opens_v1_annotations_without_restarting() {
        let annotation = read_legacy_annotation(1, "");
        assert_eq!(annotation.anchor.end_line, 7);
        assert_eq!(annotation.note.as_deref(), Some("saved note"));
        assert!(!annotation.starred);
        assert_eq!(annotation.status, AnnotationStatus::Normal);
    }

    #[test]
    fn recovers_interrupted_v1_migration() {
        let annotation = read_legacy_annotation(
            1,
            "alter table annotations add column end_line integer not null default 0;",
        );
        assert_eq!(annotation.anchor.end_line, 7);
        assert_eq!(annotation.note.as_deref(), Some("saved note"));
    }

    #[test]
    fn recovers_interrupted_v2_migration() {
        let annotation = read_legacy_annotation(
            2,
            "alter table annotations add column end_line integer not null default 0;
             update annotations set end_line = 9;
             alter table annotations add column starred integer not null default 0;
             update annotations set starred = 1;",
        );
        assert_eq!(annotation.anchor.end_line, 9);
        assert_eq!(annotation.note.as_deref(), Some("saved note"));
        assert!(annotation.starred);
        assert_eq!(annotation.status, AnnotationStatus::Normal);
    }

    #[test]
    fn reopening_database_preserves_annotation_tags_and_order() {
        let path = std::env::temp_dir().join(format!(
            "tbr-plus-annotations-{}.sqlite",
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos(),
        ));
        let book_id = BookId::from_content(b"book", "A Book", Some("Ada"));
        let lines = vec![Line::new("first quote"), Line::new("second quote")];
        {
            let mut store = AnnotationStore::open(&path).unwrap();
            store
                .upsert_book(&book_id, "A Book", Some("Ada"), "C:/books/book.txt")
                .unwrap();
            store
                .create(
                    &book_id,
                    NewAnnotation::new(
                        Anchor::new(0, 0, 0, 0, 0, 5, &lines).unwrap(),
                        AnnotationColor::Yellow,
                        None,
                        vec!["systems".into()],
                    ),
                )
                .unwrap();
            store
                .create(
                    &book_id,
                    NewAnnotation::new(
                        Anchor::new(0, 0, 1, 0, 1, 6, &lines).unwrap(),
                        AnnotationColor::Blue,
                        Some("keep this".into()),
                        vec!["rust".into(), "systems".into()],
                    ),
                )
                .unwrap();
        }
        {
            let store = AnnotationStore::open(&path).unwrap();
            let annotations = store.list_for_book(&book_id).unwrap();
            assert_eq!(annotations.len(), 2);
            assert_eq!(annotations[0].anchor.quote(), "first");
            assert_eq!(annotations[1].tags, vec!["rust", "systems"]);
            assert_eq!(annotations[1].note.as_deref(), Some("keep this"));
        }
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn update_replaces_annotation_fields_and_delete_removes_it() {
        let path = std::env::temp_dir().join(format!(
            "tbr-plus-annotations-{}.sqlite",
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos(),
        ));
        let book_id = BookId::from_content(b"book", "A Book", None);
        let lines = vec![Line::new("first quote"), Line::new("second quote")];
        let mut store = AnnotationStore::open(&path).unwrap();
        store
            .upsert_book(&book_id, "A Book", None, "C:/books/book.txt")
            .unwrap();
        let id = store
            .create(
                &book_id,
                NewAnnotation::new(
                    Anchor::new(0, 0, 0, 0, 0, 5, &lines).unwrap(),
                    AnnotationColor::Yellow,
                    None,
                    vec!["draft".into()],
                ),
            )
            .unwrap();
        store
            .update(
                id,
                NewAnnotation::new(
                    Anchor::new(0, 0, 1, 0, 1, 6, &lines).unwrap(),
                    AnnotationColor::Red,
                    Some("revised".into()),
                    vec!["rust".into(), "systems".into()],
                ),
            )
            .unwrap();
        let annotations = store.list_for_book(&book_id).unwrap();
        assert_eq!(annotations.len(), 1);
        assert_eq!(annotations[0].anchor.quote(), "second");
        assert_eq!(annotations[0].color, AnnotationColor::Red);
        assert_eq!(annotations[0].tags, vec!["rust", "systems"]);
        store.delete(id).unwrap();
        assert!(store.list_for_book(&book_id).unwrap().is_empty());
        drop(store);
        std::fs::remove_file(path).unwrap();
    }
}
