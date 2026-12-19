//! UTF-8 books need one scan to hash the original bytes and record window
//! boundaries. Rendering and indexing then seek independently to the same
//! source ranges. Legacy encodings are transcoded once to a private temp file.
use anyhow::{Context, Result, ensure};
use chardetng::EncodingDetector;
use encoding_rs::{CoderResult, Encoding, UTF_8};
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File},
    io::{Read, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
    sync::Arc,
    time::SystemTime,
};
use tempfile::NamedTempFile;

use super::{Block, MAX_CHARS, MAX_LINES, Position};
use crate::annotations::{Anchor, BookId};

const BUFFER: usize = 64 * 1024;
const CHANGED: &str = "文本文件已更改，请重新打开";

pub(super) struct Text {
    file: File,
    book: Arc<TextIndex>,
}

struct TextIndex {
    path: PathBuf,
    length: u64,
    modified: Option<SystemTime>,
    cache: Option<NamedTempFile>,
    starts: Vec<Position>,
    bytes: Vec<u64>,
}

impl TextIndex {
    fn check(&self) -> Result<()> {
        let metadata = fs::metadata(&self.path)?;
        ensure!(
            metadata.len() == self.length && metadata.modified().ok() == self.modified,
            CHANGED
        );
        Ok(())
    }

    fn reader(self: &Arc<Self>) -> Result<Text> {
        self.check()?;
        let file = match &self.cache {
            Some(cache) => cache.reopen()?,
            None => File::open(&self.path)?,
        };
        Ok(Text {
            file,
            book: self.clone(),
        })
    }
}

// Match common::txt_lines and Line::push, including suppressed indentation
// and UTF-8 BOM preservation, so existing character anchors stay valid.
fn ignored(c: char, offset: usize) -> bool {
    c == '\r' || c == '\0' || (offset == 0 && c != '\n' && c.is_whitespace())
}

// Never materialize a whole physical line, even when the file has no newlines.
// Return false on invalid UTF-8 so opening can retry with the legacy detector.
fn decode(
    mut input: impl Read,
    encoding: &'static Encoding,
    mut consume: impl FnMut(&str) -> Result<()>,
) -> Result<bool> {
    let mut decoder = if encoding == UTF_8 {
        encoding.new_decoder_without_bom_handling()
    } else {
        encoding.new_decoder()
    };
    let mut buf = vec![0; BUFFER];
    let mut decoded = String::with_capacity(BUFFER);
    loop {
        let n = input.read(&mut buf)?;
        let mut bytes = &buf[..n];
        loop {
            decoded.clear();
            let (status, used, malformed) = decoder.decode_to_string(bytes, &mut decoded, n == 0);
            if malformed && encoding == UTF_8 {
                return Ok(false);
            }
            consume(&decoded)?;
            bytes = &bytes[used..];
            if status == CoderResult::InputEmpty {
                break;
            }
        }
        if n == 0 {
            return Ok(true);
        }
    }
}

#[derive(Default)]
struct Boundaries {
    starts: Vec<Position>,
    bytes: Vec<u64>,
    at: Position,
    byte: u64,
    count: usize,
}

impl Boundaries {
    fn start(&mut self, byte: u64) {
        self.starts.push(self.at);
        self.bytes.push(byte);
        self.count = 0;
    }

    fn scan(&mut self, text: &str) {
        for (i, c) in text.char_indices() {
            if ignored(c, self.at.offset) {
                continue;
            }
            if c == '\n' {
                self.at.line += 1;
                self.at.offset = 0;
                if self.count >= MAX_CHARS
                    || self.at.line - self.starts.last().unwrap().line >= MAX_LINES
                {
                    self.start(self.byte + i as u64 + 1);
                }
            } else {
                if self.count >= MAX_CHARS {
                    self.start(self.byte + i as u64);
                }
                self.at.offset += 1;
                self.count += 1;
            }
        }
        self.byte += text.len() as u64;
    }
}

impl Text {
    pub fn open(path: &Path, title: &str) -> Result<(Self, BookId)> {
        let mut file = File::open(path)?;
        let metadata = file.metadata()?;
        let mut hash = Sha256::new();
        let mut bounds = Boundaries::default();
        bounds.start(0);
        let mut cache = None;
        if !decode(&mut file, UTF_8, |text| {
            hash.update(text.as_bytes());
            bounds.scan(text);
            Ok(())
        })? {
            // Encoding detection is costly on large CJK books. Only run it
            // when a UTF-8 sequence is invalid, preserving the original ID.
            file.rewind()?;
            hash = Sha256::new();
            let mut detector = EncodingDetector::new();
            let mut buf = vec![0; BUFFER];
            loop {
                let n = file.read(&mut buf)?;
                detector.feed(&buf[..n], n == 0);
                if n == 0 {
                    break;
                }
                hash.update(&buf[..n]);
            }
            let encoding = detector.guess(None, true);
            file.rewind()?;
            bounds = Boundaries::default();
            bounds.start(0);
            let mut temp = NamedTempFile::new()?;
            ensure!(
                decode(&mut file, encoding, |text| {
                    temp.write_all(text.as_bytes())?;
                    bounds.scan(text);
                    Ok(())
                })?,
                "无法解码文本"
            );
            cache = Some(temp);
        }
        bounds.bytes.push(bounds.byte);
        let index = Arc::new(TextIndex {
            path: path.to_owned(),
            length: metadata.len(),
            modified: metadata.modified().ok(),
            cache,
            starts: bounds.starts,
            bytes: bounds.bytes,
        });
        Ok((index.reader()?, BookId::finish_hash(hash, title, None)))
    }

    /// Each worker gets a separate cursor. File::try_clone shares the cursor.
    pub fn fork(&self) -> Result<Self> {
        self.book.reader()
    }

    pub fn starts(&self) -> &[Position] {
        &self.book.starts
    }

    pub fn block(&self, index: usize) -> Result<Vec<Block>> {
        let first = *self.starts().get(index).context("无效的文本范围")?;
        let start = self.book.bytes[index];
        let mut end = self.book.bytes[index + 1];
        // The newline between windows belongs to neither range. A newline
        // at EOF, in contrast, contributes a final empty logical line.
        if self
            .starts()
            .get(index + 1)
            .is_some_and(|next| next.offset == 0)
        {
            end -= 1;
        }
        let mut file = &self.file;
        file.seek(SeekFrom::Start(start))?;
        let mut body = String::new();
        let mut offset = first.offset;
        let mut input = file.take(end - start);
        ensure!(
            decode(&mut input, UTF_8, |text| {
                for c in text.chars() {
                    if ignored(c, offset) {
                        continue;
                    }
                    body.push(c);
                    offset = if c == '\n' { 0 } else { offset + 1 };
                }
                ensure!(body.len() <= MAX_CHARS * 4 + MAX_LINES, CHANGED);
                Ok(())
            })? && input.limit() == 0,
            CHANGED
        );
        self.book.check()?;
        Ok(body
            .split('\n')
            .enumerate()
            .map(|(i, text)| Block {
                line: first.line + i,
                offset: if i == 0 { first.offset } else { 0 },
                text: text.to_owned(),
                styles: vec![],
            })
            .collect())
    }

    pub fn clamp(&self, at: Position) -> Result<Position> {
        let rows = self.block(super::locate(self.starts(), at))?;
        let row = rows
            .iter()
            .rev()
            .find(|r| r.line <= at.line)
            .context("无效的位置")?;
        Ok(Position {
            line: row.line,
            offset: at
                .offset
                .min((row.offset + row.text.chars().count()).saturating_sub(1)),
        })
    }

    pub fn anchor(&self, sel: &super::Selection) -> Result<Anchor> {
        let from = Position {
            line: sel.line,
            offset: sel.start,
        };
        let to = Position {
            line: sel.end_line,
            offset: sel.end,
        };
        ensure!(from < to, "无效的选区");
        let begin = super::locate(
            self.starts(),
            Position {
                line: from.line,
                offset: from.offset.saturating_sub(32),
            },
        );
        let end = super::locate(
            self.starts(),
            Position {
                line: to.line,
                offset: to.offset.saturating_add(32),
            },
        );
        ensure!(end - begin <= 8, "选区过长");
        let mut prefix = String::new();
        let mut quote = String::new();
        let mut suffix = String::new();
        let mut valid_start = false;
        let mut valid_end = false;
        for index in begin..=end {
            for row in self.block(index)? {
                if row.line < from.line || row.line > to.line {
                    continue;
                }
                if row.offset == 0 && row.line > from.line {
                    quote.push('\n');
                }
                let last = row.offset + row.text.chars().count();
                valid_start |= row.line == from.line && (row.offset..=last).contains(&from.offset);
                valid_end |= row.line == to.line && (row.offset..=last).contains(&to.offset);
                for (i, ch) in row.text.chars().enumerate() {
                    let pos = Position {
                        line: row.line,
                        offset: row.offset + i,
                    };
                    if pos < from {
                        if from.offset - pos.offset <= 32 {
                            prefix.push(ch);
                        }
                    } else if pos < to {
                        quote.push(ch);
                    } else if pos.offset - to.offset < 32 {
                        suffix.push(ch);
                    }
                }
            }
        }
        ensure!(valid_start && valid_end, "选区超出正文");
        Ok(Anchor::from_parts(
            0,
            0,
            sel.line,
            sel.start,
            sel.end_line,
            sel.end,
            quote,
            prefix,
            suffix,
        ))
    }
}
