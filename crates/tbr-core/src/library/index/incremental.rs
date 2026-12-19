use std::collections::BTreeMap;

use super::{BookId, LibraryDocument, LibraryIndex, Result, params, searchable};
use crate::annotations::Annotation;
use rusqlite::{OptionalExtension, TransactionBehavior};

#[derive(Default)]
struct Metadata<'a> {
    old_note: Option<String>,
    old_tags: String,
    notes: Vec<&'a str>,
    tags: Vec<&'a str>,
}

impl LibraryIndex {
    pub(crate) fn completed(&self, id: &BookId, path: &str) -> Result<Option<Vec<u8>>> {
        Ok(self
            .connection
            .query_row(
                "select stamp from library_index_state where book_id=? and path=?",
                params![id.as_bytes().as_slice(), path],
                |row| row.get(0),
            )
            .optional()?)
    }

    pub(crate) fn finish(&self, id: &BookId, path: &str, stamp: &[u8]) -> Result<()> {
        self.connection.execute(
            "insert or replace into library_index_state values(?,?,?)",
            params![id.as_bytes().as_slice(), path, stamp],
        )?;
        Ok(())
    }

    pub(crate) fn begin_book(&mut self, id: &BookId, path: &str) -> Result<()> {
        let key = id.as_bytes().as_slice();
        self.connection.execute(
            "delete from library_index_state where book_id=? or path=?",
            params![key, path],
        )?;
        // Keep writer transactions short so searches and note edits can interleave.
        loop {
            // Acquire the writer before selecting IDs. Otherwise a concurrent
            // annotation commit can invalidate our snapshot before DELETE.
            let tx = self
                .connection
                .transaction_with_behavior(TransactionBehavior::Immediate)?;
            let ids = tx
                .prepare(
                    "select document_id from library_documents
                     where book_id=? or source_path=? limit 256",
                )?
                .query_map(params![key, path], |row| row.get::<_, i64>(0))?
                .collect::<rusqlite::Result<Vec<_>>>()?;
            if ids.is_empty() {
                break;
            }
            for row in ids {
                tx.prepare_cached("delete from library_fts where rowid=?")?
                    .execute([row])?;
                tx.prepare_cached("delete from library_documents where document_id=?")?
                    .execute([row])?;
            }
            tx.commit()?;
        }
        Ok(())
    }

    pub(crate) fn append(&mut self, documents: &[(LibraryDocument, usize)]) -> Result<()> {
        let tx = self.connection.transaction()?;
        for (doc, offset) in documents {
            Self::insert(&tx, doc, *offset)?;
        }
        tx.commit()?;
        Ok(())
    }

    pub(crate) fn update_notes(&mut self, id: &BookId, notes: &[Annotation]) -> Result<usize> {
        let key = id.as_bytes().as_slice();
        // Use the partial index for previously annotated rows (including
        // deletions), and the location index for the current annotations.
        let mut affected = BTreeMap::<i64, Metadata>::new();
        {
            let mut previous = self.connection.prepare(
                "select document_id, note, tags from library_documents
                 where book_id=? and (note is not null or tags <> '')",
            )?;
            let mut rows = previous.query([key])?;
            while let Some(row) = rows.next()? {
                let fields = affected.entry(row.get(0)?).or_default();
                fields.old_note = row.get(1)?;
                fields.old_tags = row.get(2)?;
            }
            // Intersect half-open character ranges, since a source line can
            // span multiple windows. SQLite length(TEXT) counts Unicode chars.
            let mut locate = self.connection.prepare(
                "select document_id from library_documents
                 where book_id=?1 and inner_book=?2 and chapter_index=?3
                   and line between ?4 and ?5
                   and (line < ?5 or char_offset < ?7)
                   and (line > ?4 or char_offset + length(body) > ?6)",
            )?;
            for note in notes {
                if note.note.is_none() && note.tags.is_empty() {
                    continue;
                }
                let a = &note.anchor;
                let mut rows = locate.query(params![
                    key,
                    a.inner_book,
                    a.chapter,
                    a.line,
                    a.end_line,
                    a.start_char,
                    a.end_char
                ])?;
                while let Some(row) = rows.next()? {
                    let fields = affected.entry(row.get(0)?).or_default();
                    fields.notes.extend(note.note.as_deref());
                    fields.tags.extend(note.tags.iter().map(String::as_str));
                }
            }
        }
        let changes = affected
            .into_iter()
            .filter_map(|(row, fields)| {
                let note = (!fields.notes.is_empty()).then(|| fields.notes.join("\n"));
                let tags = fields.tags.join(" ");
                (note != fields.old_note || tags != fields.old_tags).then_some((row, note, tags))
            })
            .collect::<Vec<_>>();
        for (i, batch) in changes.chunks(128).enumerate() {
            let tx = self.connection.transaction()?;
            if i == 0 {
                // If interrupted, recheck notes even if the user later
                // reverts to the previous stamp. Keep the completed body.
                tx.execute(
                    "update library_index_state set stamp=x'' where book_id=?",
                    [key],
                )?;
            }
            for (row, note, tags) in batch {
                tx.prepare_cached(
                    "update library_documents set note=?,tags=? where document_id=?",
                )?
                .execute(params![note, tags, row])?;
                tx.prepare_cached("update library_fts set note=?,tags=? where rowid=?")?
                    .execute(params![
                        note.as_deref().map(searchable),
                        searchable(tags),
                        row
                    ])?;
            }
            tx.commit()?;
        }
        Ok(changes.len())
    }
}
