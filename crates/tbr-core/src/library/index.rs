use std::path::Path;

use anyhow::Result;
use rusqlite::{Connection, params};
mod incremental;

use crate::annotations::BookId;

#[derive(Clone, Debug)]
pub struct LibraryDocument {
    pub book_id: BookId,
    pub book_title: String,
    pub source_path: String,
    pub chapter: String,
    pub inner_book: usize,
    pub chapter_index: usize,
    pub line: usize,
    pub body: String,
    pub note: Option<String>,
    pub tags: Vec<String>,
}

#[derive(Clone, Debug)]
pub struct SearchHit {
    pub offset: usize,
    pub book_id: BookId,
    pub book_title: String,
    pub source_path: Option<String>,
    pub chapter: String,
    pub inner_book: usize,
    pub chapter_index: usize,
    pub line: usize,
    pub body: String,
    pub note: Option<String>,
}

pub struct LibraryIndex {
    connection: Connection,
}

impl LibraryIndex {
    pub fn open(path: &Path) -> Result<Self> {
        let connection = Connection::open(path)?;
        // Keep a search snapshot from blocking the background index writer.
        connection.pragma_update(None, "journal_mode", "WAL")?;
        connection.execute_batch(
            "
create table if not exists library_documents (
    document_id integer primary key,
    book_id blob not null,
    book_title text not null,
    source_path text not null default '',
    chapter text not null,
    inner_book integer not null default 0,
    chapter_index integer not null default 0,
    line integer not null,
    body text not null,
    note text,
    tags text not null
);
create virtual table if not exists library_fts using fts5(
    title, chapter, body, note, tags, tokenize='unicode61'
);
create index if not exists library_documents_book on library_documents(book_id);
",
        )?;
        ensure_column(
            &connection,
            "library_documents",
            "source_path",
            "text not null default ''",
        )?;
        ensure_column(
            &connection,
            "library_documents",
            "inner_book",
            "integer not null default 0",
        )?;
        ensure_column(
            &connection,
            "library_documents",
            "chapter_index",
            "integer not null default 0",
        )?;
        ensure_column(
            &connection,
            "library_documents",
            "char_offset",
            "integer not null default 0",
        )?;
        connection.execute_batch(
            "
create table if not exists library_index_state (
    book_id blob primary key,
    path text not null,
    stamp blob not null
);
create index if not exists library_location on library_documents(book_id,chapter_index,line,char_offset);
create index if not exists library_path on library_documents(source_path);
create index if not exists library_annotated on library_documents(book_id)
    where note is not null or tags <> '';
create table if not exists library_boundaries (
    current_id integer primary key,
    previous_id integer not null,
    pair text not null collate nocase
);
create index if not exists library_boundary_pair on library_boundaries(pair);
create trigger if not exists library_remove_boundary after delete on library_documents
    when old.char_offset > 0 begin
        delete from library_boundaries where current_id=old.document_id;
    end;
",
        )?;
        // Older releases indexed Chinese bigrams. Rebuild only derived FTS
        // rows from the local snapshot, atomically, without reopening books.
        let tx = connection.unchecked_transaction()?;
        tx.execute_batch(
            "create table if not exists library_format (version integer primary key)",
        )?;
        if tx.execute("insert or ignore into library_format values(2)", [])? == 1 {
            let mut select = tx.prepare(
                "select document_id, book_title, chapter, body, note, tags from library_documents",
            )?;
            let mut rows = select.query([])?;
            let mut write = tx.prepare("insert or replace into library_fts(rowid,title,chapter,body,note,tags) values(?,?,?,?,?,?)")?;
            while let Some(row) = rows.next()? {
                write.execute(params![
                    row.get::<_, i64>(0)?,
                    searchable(&row.get::<_, String>(1)?),
                    searchable(&row.get::<_, String>(2)?),
                    searchable(&row.get::<_, String>(3)?),
                    row.get::<_, Option<String>>(4)?.as_deref().map(searchable),
                    searchable(&row.get::<_, String>(5)?)
                ])?;
            }
        }
        tx.commit()?;
        Ok(Self { connection })
    }

    fn insert(transaction: &Connection, document: &LibraryDocument, offset: usize) -> Result<()> {
        let tags = document.tags.join(" ");
        transaction
            .prepare_cached(
                "insert into library_documents (book_id, book_title, source_path, chapter,
             inner_book, chapter_index, line, body, note, tags, char_offset)
             values (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
            )?
            .execute(params![
                document.book_id.as_bytes().as_slice(),
                document.book_title,
                document.source_path,
                document.chapter,
                document.inner_book,
                document.chapter_index,
                document.line,
                document.body,
                document.note,
                tags,
                offset,
            ])?;
        let id = transaction.last_insert_rowid();
        // A split inside a word or a Chinese bigram removes it from both FTS
        // rows. Index just the boundary pair, keeping the source and note
        // ranges disjoint. Never join across a skipped whitespace-only block.
        if offset > 0 {
            transaction
                .prepare_cached(
                    "insert into library_boundaries(current_id, previous_id, pair)
                     select ?1, document_id, substr(body, -1) || substr(?2, 1, 1)
                     from library_documents
                     where book_id=?3 and chapter_index=?4 and line=?5 and inner_book=?6
                       and char_offset < ?7 and char_offset + length(body) = ?7
                     order by char_offset desc limit 1",
                )?
                .execute(params![
                    id,
                    document.body,
                    document.book_id.as_bytes().as_slice(),
                    document.chapter_index,
                    document.line,
                    document.inner_book,
                    offset,
                ])?;
        }
        transaction
            .prepare_cached(
                "insert into library_fts(rowid, title, chapter, body, note, tags)
             values (?, ?, ?, ?, ?, ?)",
            )?
            .execute(params![
                id,
                searchable(&document.book_title),
                searchable(&document.chapter),
                searchable(&document.body),
                document.note.as_deref().map(searchable),
                searchable(&tags),
            ])?;

        Ok(())
    }

    pub fn search(&self, query: &str, limit: usize) -> Result<Vec<SearchHit>> {
        self.search_in(query, limit, None)
    }

    pub fn search_in(
        &self,
        query: &str,
        limit: usize,
        book: Option<&BookId>,
    ) -> Result<Vec<SearchHit>> {
        let scope = book.map(|id| id.as_bytes().as_slice());
        let terms = query
            .split_whitespace()
            .map(searchable)
            .map(|term| format!("\"{}\"", term.replace('"', "\"\"")))
            .collect::<Vec<_>>()
            .join(" ");
        if terms.is_empty() {
            return Ok(vec![]);
        }
        let mut statement = self.connection.prepare(
            "
select d.book_id, d.book_title, d.source_path, d.chapter, d.inner_book, d.chapter_index, d.line, d.body, d.note, d.char_offset
from library_fts
join library_documents d on d.document_id = library_fts.rowid
where library_fts match ?1 and (?3 is null or d.book_id = ?3)
  and (?2 = '' or instr(lower(d.body), ?2) or instr(lower(d.book_title), ?2)
       or instr(lower(d.chapter), ?2) or instr(lower(d.note), ?2) or instr(lower(d.tags), ?2))
order by bm25(library_fts, 5.0, 3.0, 1.0, 4.0, 4.0)
limit ?
",
        )?;
        let hit = |row: &rusqlite::Row<'_>| {
            let bytes: Vec<u8> = row.get(0)?;
            let book_id =
                BookId::from_bytes(bytes.as_slice()).ok_or(rusqlite::Error::InvalidQuery)?;
            let source_path = row.get::<_, String>(2)?;
            Ok(SearchHit {
                offset: row.get(9)?,
                book_id,
                book_title: row.get(1)?,
                source_path: (!source_path.is_empty()).then_some(source_path),
                chapter: row.get(3)?,
                inner_book: row.get::<_, i64>(4)? as usize,
                chapter_index: row.get::<_, i64>(5)? as usize,
                line: row.get::<_, i64>(6)? as usize,
                body: row.get(7)?,
                note: row.get(8)?,
            })
        };
        // FTS ignores punctuation. A single Chinese phrase must also exist
        // contiguously in one original field, before ranking and limiting.
        let literal = if query.trim().chars().any(is_cjk) && query.split_whitespace().count() == 1 {
            query.trim().to_ascii_lowercase()
        } else {
            String::new()
        };
        let mut hits = statement
            .query_map(params![terms, literal, scope, limit as i64], hit)?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        if hits.len() == limit {
            return Ok(hits);
        }
        // Probe each possible split of the literal query by its indexed pair.
        // Only return matches that actually span the two adjacent source rows.
        let mut boundaries = self.connection.prepare(
            "with recursive cuts(i) as (
                 select 1 where length(?1) > 1
                 union all select i + 1 from cuts where i + 1 < length(?1)
             )
             select d.book_id, d.book_title, d.source_path, d.chapter, d.inner_book,
                    d.chapter_index, d.line, substr(p.body, -i) || d.body, d.note, d.char_offset - i
             from cuts
             join library_boundaries b on b.pair=substr(?1,i,2)
             join library_documents p on p.document_id=b.previous_id
             join library_documents d on d.document_id=b.current_id
             where (?3 is null or d.book_id = ?3) and substr(p.body,-i)=substr(?1,1,i) collate nocase
               and substr(d.body,1,length(?1)-i)=substr(?1,i+1) collate nocase
             limit ?2",
        )?;
        for result in boundaries.query_map(params![query.trim(), limit as i64, scope], hit)? {
            let found = result?;
            if hits.iter().any(|h| {
                h.book_id == found.book_id
                    && h.inner_book == found.inner_book
                    && h.chapter_index == found.chapter_index
                    && h.line == found.line
            }) {
                continue;
            }
            hits.push(found);
            if hits.len() == limit {
                break;
            }
        }
        Ok(hits)
    }
}

fn ensure_column(
    connection: &Connection,
    table: &str,
    column: &str,
    definition: &str,
) -> Result<()> {
    let mut statement = connection.prepare(&format!("pragma table_info({table})"))?;
    let exists = statement
        .query_map([], |row| row.get::<_, String>(1))?
        .collect::<rusqlite::Result<Vec<_>>>()?
        .iter()
        .any(|name| name == column);
    if !exists {
        connection.execute_batch(&format!(
            "alter table {table} add column {column} {definition}"
        ))?;
    }
    Ok(())
}

// Separate Han scalars for unicode61, keeping adjacent Latin runs intact.
// Each whitespace-delimited input term is queried as an ordered FTS phrase.
fn searchable(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut previous_han = false;
    for ch in text.chars() {
        let han = is_cjk(ch);
        if !out.is_empty() && (han || previous_han) {
            out.push(' ');
        }
        out.push(ch);
        previous_han = han;
    }
    out
}

fn is_cjk(ch: char) -> bool {
    matches!(ch, '\u{3400}'..='\u{4dbf}' | '\u{4e00}'..='\u{9fff}' | '\u{20000}'..='\u{323af}')
}

impl SearchHit {
    /// Keep the stored segment offset stable for callers that need the full row.
    pub fn preview(&self, query: &str) -> (usize, String) {
        let query = query.trim().to_ascii_lowercase();
        let locate = |text: &str| {
            let folded = text.to_ascii_lowercase();
            folded
                .find(&query)
                .or_else(|| query.split_whitespace().find_map(|word| folded.find(word)))
                .map(|pos| text[..pos].chars().count())
        };
        let snippet = |text: &str, pos: usize| {
            let start = pos.saturating_sub(40);
            let mut result = String::new();
            if start > 0 {
                result.push('…');
            }
            result.extend(text.chars().skip(start).take(140));
            result
        };
        if let Some(pos) = locate(&self.body) {
            (self.offset + pos, snippet(&self.body, pos))
        } else if let Some(note) = &self.note
            && let Some(pos) = locate(note)
        {
            (self.offset, format!("批注 · {}", snippet(note, pos)))
        } else {
            (self.offset, snippet(&self.body, 0))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{LibraryDocument, LibraryIndex, searchable};
    use crate::annotations::BookId;

    #[test]
    fn cjk_queries_preserve_individual_characters() {
        assert_eq!(searchable("进程调度"), "进 程 调 度");
    }

    #[test]
    fn search_ranks_title_match_above_body_match() -> anyhow::Result<()> {
        let mut index = LibraryIndex::open(std::path::Path::new(":memory:"))?;
        for (title, body) in [("needle", "zebra"), ("other", "needle")] {
            let book_id = BookId::from_content(title.as_bytes(), title, None);
            index.append(&[(
                LibraryDocument {
                    book_id: book_id.clone(),
                    book_title: title.into(),
                    source_path: String::new(),
                    chapter: String::new(),
                    inner_book: 0,
                    chapter_index: 0,
                    line: 0,
                    body: body.into(),
                    note: None,
                    tags: vec![],
                },
                0,
            )])?;
        }

        let hits = index.search("needle", 1)?;
        assert_eq!(
            hits.first().map(|hit| hit.book_title.as_str()),
            Some("needle")
        );
        Ok(())
    }

    #[test]
    fn search_matches_literal_keywords_across_fields() {
        let mut index = LibraryIndex::open(std::path::Path::new(":memory:")).unwrap();
        let book_id = BookId::from_content(b"one", "OSTEP", None);
        index
            .append(&[(
                LibraryDocument {
                    book_id: book_id.clone(),
                    book_title: "OSTEP".into(),
                    source_path: "C:/books/ostep.epub".into(),
                    chapter: "调度".into(),
                    inner_book: 0,
                    chapter_index: 2,
                    line: 7,
                    body: "进程调度决定下一个运行者。".into(),
                    note: Some("复习调度器".into()),
                    tags: vec!["操作系统".into(), "well-known".into(), "C++".into()],
                },
                0,
            )])
            .unwrap();
        assert_eq!(index.search("进程调度", 10).unwrap().len(), 1);
        let hit = &index.search("调度器", 10).unwrap()[0];
        assert_eq!(hit.book_title, "OSTEP");
        assert_eq!(hit.source_path.as_deref(), Some("C:/books/ostep.epub"));
        for query in ["well-known C++", "(well-known)", "\"C++", "C++ 调度器"] {
            assert_eq!(index.search(query, 10).unwrap().len(), 1, "{query}");
        }
        for query in ["C++ missing", "+++"] {
            assert!(index.search(query, 10).unwrap().is_empty(), "{query}");
        }
    }
}
