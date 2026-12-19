use super::text::Text;
use crate::{
    book::{Book, Line},
    html_parser::{FontWeightValue, TextDecorationLine, TextStyle},
};
use anyhow::{Context, Result};
use serde::Serialize;

pub(super) const MAX_LINES: usize = 64;
pub(super) const MAX_CHARS: usize = 12288;

#[derive(Default, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct Position {
    pub line: usize,
    pub offset: usize,
}

pub(super) fn locate(starts: &[Position], at: Position) -> usize {
    starts.partition_point(|p| *p <= at).saturating_sub(1)
}

#[derive(Serialize)]
pub struct Block {
    pub line: usize,
    pub offset: usize,
    pub text: String,
    pub styles: Vec<Run>,
}

#[derive(Serialize)]
pub struct Run {
    pub start: usize,
    pub end: usize,
    pub kind: &'static str,
    pub value: f32,
}

pub(super) enum Source {
    Text(Text),
    Book {
        book: Box<dyn Book>,
        starts: Vec<Position>,
    },
}

impl Source {
    pub fn book(book: Box<dyn Book>) -> Self {
        let starts = boundaries(book.lines());
        Self::Book { book, starts }
    }

    pub fn starts(&self) -> &[Position] {
        match self {
            Self::Text(text) => text.starts(),
            Self::Book { starts, .. } => starts,
        }
    }

    pub fn count(&self) -> usize {
        match self {
            Self::Text(_) => 1,
            Self::Book { book, .. } => book.chapter_count(),
        }
    }

    pub fn goto(&mut self, chapter: usize) -> Result<usize> {
        match self {
            Self::Text(_) => Ok(0),
            Self::Book { book, starts } => {
                let actual = book.goto_chapter(chapter)?.context("章节为空")?;
                *starts = boundaries(book.lines());
                book.trim_chapters();
                Ok(actual)
            }
        }
    }

    pub fn clamp(&self, at: Position) -> Result<Position> {
        match self {
            Self::Text(text) => text.clamp(at),
            Self::Book { book, .. } => {
                let line = at.line.min(book.lines().len().saturating_sub(1));
                let len = book.lines().get(line).context("章节为空")?.len();
                Ok(Position {
                    line,
                    offset: at.offset.min(len.saturating_sub(1)),
                })
            }
        }
    }

    pub fn window(&self, index: usize) -> Result<Vec<Block>> {
        match self {
            Self::Text(text) => text.block(index),
            Self::Book { book, starts } => {
                let first = *starts.get(index).context("无效的正文范围")?;
                let next = starts.get(index + 1).copied().unwrap_or(Position {
                    line: book.lines().len(),
                    offset: 0,
                });
                let mut rows = vec![];
                for line in first.line..next.line + usize::from(next.offset > 0) {
                    let row = &book.lines()[line];
                    let offset = if line == first.line { first.offset } else { 0 };
                    let end = if line == next.line {
                        next.offset
                    } else {
                        row.len()
                    };
                    let mut text = String::new();
                    row.sub_str(&mut text, offset..end);
                    let styles = row
                        .styles
                        .iter()
                        .rev()
                        .filter_map(|(style, range)| {
                            let start = offset.max(range.start);
                            let end = end.min(range.end);
                            if start >= end {
                                return None;
                            }
                            let (kind, value) = match style {
                                TextStyle::Semantic(tag) => (*tag, 0.),
                                TextStyle::Image(_) => ("image", 0.),
                                TextStyle::FontFamily(id) => ("font", *id as f32),
                                TextStyle::FontSize(size) => {
                                    ("size", size.factor().clamp(0.65, 2.5))
                                }
                                TextStyle::FontWeight(weight) => (
                                    "weight",
                                    match weight {
                                        FontWeightValue::Bolder => 700.,
                                        FontWeightValue::Lighter => 300.,
                                        FontWeightValue::Absolute(w) => w.numeric() as f32,
                                    },
                                ),
                                TextStyle::Decoration(d)
                                    if d.line.contains(TextDecorationLine::Underline) =>
                                {
                                    ("u", 0.)
                                }
                                TextStyle::Decoration(d)
                                    if d.line.contains(TextDecorationLine::LineThrough) =>
                                {
                                    ("del", 0.)
                                }
                                _ => return None,
                            };
                            Some(Run {
                                start: start - offset,
                                end: end - offset,
                                kind,
                                value,
                            })
                        })
                        .collect();
                    rows.push(Block {
                        line,
                        offset,
                        text,
                        styles,
                    });
                }
                Ok(rows)
            }
        }
    }
}

fn boundaries(lines: &[Line]) -> Vec<Position> {
    let mut starts = vec![Position::default()];
    let mut count = 0;
    for (line, row) in lines.iter().enumerate() {
        if line - starts.last().unwrap().line >= MAX_LINES || count >= MAX_CHARS {
            starts.push(Position { line, offset: 0 });
            count = 0;
        }
        let mut offset = 0;
        while row.len() - offset > MAX_CHARS - count {
            offset += MAX_CHARS - count;
            starts.push(Position { line, offset });
            count = 0;
        }
        count += row.len() - offset;
    }
    starts
}
