use std::error::Error;
use std::fmt::{Debug, Display, Formatter, Write};
use std::fs::OpenOptions;
use std::io::Read;
use std::ops::Range;
use std::slice::Iter;

use anyhow::{Result, anyhow};
use fancy_regex::Regex;

use crate::book::epub::EpubLoader;
use crate::book::haodoo::HaodooLoader;
use crate::book::html::HtmlLoader;
use crate::book::txt::TxtLoader;
use crate::common::TraceInfo;
use crate::common::char_index_for_byte;
use crate::config::{BookLoadingInfo, ReadingInfo};
use crate::container::BookContent;
use crate::container::BookContent::{Buf, File, Path};
use crate::html_parser::{ImageStyle, TextStyle};
use crate::list::Listable;

mod epub;
pub use epub::epub_cover;
mod haodoo;
mod html;
mod txt;

pub const EMPTY_CHAPTER_CONTENT: &str = "No content.";
pub const IMAGE_CHAR: char = '🖼';

pub struct Line {
    chars: Vec<char>,
    pub(crate) styles: Vec<(TextStyle, Range<usize>)>,
}

pub struct Link<'a> {
    pub index: usize,
    pub target: &'a str,
    pub range: &'a Range<usize>,
}

impl Display for Line {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        for ch in &self.chars {
            f.write_char(*ch)?
        }
        Ok(())
    }
}

impl Line {
    #[inline]
    fn with_chars(chars: Vec<char>) -> Self {
        Line {
            chars,
            styles: vec![],
        }
    }

    pub fn new(str: &str) -> Self {
        let mut chars = vec![];
        for ch in str.chars() {
            chars.push(ch);
        }
        Self::with_chars(chars)
    }

    pub fn concat(&mut self, str: &str) {
        if str.is_empty() {
            return;
        }
        let mut ignore_whitespace = true;
        for ch in str.chars() {
            if ch == '\r' {
                continue;
            }
            if ch == '\n' {
                ignore_whitespace = true;
                continue;
            }
            if ignore_whitespace && ch.is_ascii_whitespace() {
                continue;
            } else {
                ignore_whitespace = false;
            }
            self.chars.push(ch);
        }
    }

    #[inline]
    pub fn push_style(&mut self, style: TextStyle, range: Range<usize>) {
        self.styles.push((style, range));
    }

    #[inline]
    pub fn push(&mut self, ch: char) {
        if ch == '\0' {
            return;
        }
        self.chars.push(ch);
    }

    #[inline]
    pub fn len(&self) -> usize {
        self.chars.len()
    }

    #[inline]
    pub fn is_empty(&self) -> bool {
        self.chars.is_empty()
    }

    #[inline]
    pub fn char_at(&self, index: usize) -> Option<char> {
        self.chars.get(index).copied()
    }

    #[inline]
    pub fn iter(&self) -> Iter<'_, char> {
        self.chars.iter()
    }

    pub fn search_pattern_once(
        &self,
        regex: &Regex,
        start: Option<usize>,
        stop: Option<usize>,
        rev: bool,
    ) -> Option<Range<usize>> {
        let mut line = String::new();
        let start = start.unwrap_or(0);
        let stop = stop.unwrap_or(self.len());
        for index in start..stop {
            line.push(self.chars[index])
        }
        find_pattern(&line, stop - start, regex, start, rev)
    }

    pub fn link_iter<F, T>(&self, forward: bool, f: F) -> Option<T>
    where
        F: Fn(Link) -> (bool, Option<T>),
    {
        let range = 0..self.styles.len();
        let indeies: Vec<usize> = if forward {
            range.collect()
        } else {
            range.rev().collect()
        };
        for index in indeies {
            let style = &self.styles[index];
            match style {
                (TextStyle::Link(target), range) => {
                    let (stop, found) = f(Link {
                        index,
                        target,
                        range,
                    });
                    if stop {
                        return found;
                    }
                }
                _ => continue,
            }
        }
        None
    }

    pub fn link_at(&self, link_index: usize) -> Option<Link<'_>> {
        if let Some((TextStyle::Link(target), range)) = self.styles.get(link_index) {
            Some(Link {
                index: link_index,
                target,
                range,
            })
        } else {
            None
        }
    }

    pub fn image_at(&self, char_offset: usize) -> Option<&ImageStyle> {
        for style in self.styles.iter().rev() {
            if let (TextStyle::Image(image), range) = style
                && range.contains(&char_offset)
            {
                return Some(image);
            }
        }
        None
    }

    pub fn sub_str(&self, target: &mut String, range: Range<usize>) {
        target.clear();
        for idx in range {
            target.push(self.chars[idx]);
        }
    }
}

impl Default for Line {
    fn default() -> Self {
        Self::with_chars(vec![])
    }
}

impl PartialEq for Line {
    fn eq(&self, other: &Self) -> bool {
        let len = self.len();
        if len != other.len() {
            return false;
        }
        let mut iter1 = self.chars.iter();
        let mut iter2 = self.chars.iter();
        loop {
            if let Some(ch1) = iter1.next() {
                let ch2 = iter2.next().unwrap();
                if ch1 != ch2 {
                    return false;
                }
            } else {
                break;
            }
        }
        true
    }
}

pub enum LoadingChapter {
    Index(usize),
    Last,
}

pub struct TocInfo<'a> {
    pub title: &'a str,
    pub index: usize,
    pub level: usize,
}

impl<'a> Listable for TocInfo<'a> {
    #[inline]
    fn title(&self) -> &str {
        self.title
    }

    #[inline]
    fn id(&self) -> usize {
        self.index
    }
}

pub trait Book: Send + Sync {
    #[inline]
    fn name(&self) -> Option<&str> {
        None
    }
    #[inline]
    fn chapter_count(&self) -> usize {
        1
    }
    fn prev_chapter(&mut self) -> Result<Option<usize>> {
        let current = self.current_chapter();
        if current == 0 {
            Ok(None)
        } else {
            self.goto_chapter(current - 1)
        }
    }

    fn next_chapter(&mut self) -> Result<Option<usize>> {
        self.goto_chapter(self.current_chapter() + 1)
    }

    fn goto_chapter(&mut self, chapter_index: usize) -> Result<Option<usize>> {
        if chapter_index >= self.chapter_count() {
            Ok(None)
        } else {
            Ok(Some(chapter_index))
        }
    }
    #[inline]
    fn current_chapter(&self) -> usize {
        0
    }
    #[inline]
    fn title(&self, _line: usize, _offset: usize) -> Option<&str> {
        None
    }
    #[inline]
    fn toc_index(&self, _line: usize, _offset: usize) -> usize {
        0
    }
    #[inline]
    fn toc_iterator(&self) -> Option<Box<dyn Iterator<Item = TocInfo<'_>> + '_>> {
        None
    }
    #[inline]
    fn toc_position(&mut self, _toc_index: usize) -> Option<TraceInfo> {
        None
    }
    fn lines(&self) -> &Vec<Line>;

    fn embedded_image(&self, _href: &str) -> Option<Vec<u8>> {
        None
    }
    fn embedded_font(&self, _family: u16) -> Option<Vec<u8>> {
        None
    }
    fn trim_chapters(&mut self) {}

    #[inline]
    fn leading_space(&self) -> usize {
        2
    }
    #[inline]
    fn link_position(&mut self, _line: usize, _link_index: usize) -> Option<TraceInfo> {
        None
    }
}

pub struct BookLoader {
    loaders: Vec<Box<dyn Loader>>,
}

pub(crate) trait Loader: Send + Sync {
    fn extensions(&self) -> &Vec<&'static str>;
    fn support(&self, filename: &str) -> bool {
        let filename = filename.to_lowercase();
        for extension in self.extensions() {
            if filename.ends_with(extension) {
                return true;
            }
        }
        false
    }
    fn load_file(
        &self,
        filename: &str,
        mut file: std::fs::File,
        loading_chapter: LoadingChapter,
        loading: BookLoadingInfo,
    ) -> Result<(Box<dyn Book>, ReadingInfo)> {
        let mut content: Vec<u8> = Vec::new();
        file.read_to_end(&mut content)?;
        self.load_buf(filename, content, loading_chapter, loading)
    }

    fn load_buf(
        &self,
        filename: &str,
        content: Vec<u8>,
        loading_chapter: LoadingChapter,
        loading: BookLoadingInfo,
    ) -> Result<(Box<dyn Book>, ReadingInfo)>;
}

impl BookLoader {
    pub fn support(&self, filename: &str) -> bool {
        for loader in self.loaders.iter() {
            if loader.support(filename) {
                return true;
            }
        }
        false
    }

    pub fn load(
        &self,
        filename: &str,
        content: BookContent,
        loading_chapter: LoadingChapter,
        loading: BookLoadingInfo,
    ) -> Result<(Box<dyn Book>, ReadingInfo)> {
        for loader in self.loaders.iter() {
            if loader.support(filename) {
                let (book, mut reading) = match content {
                    File(filepath) => {
                        let file = OpenOptions::new().read(true).open(filepath)?;
                        loader.load_file(filename, file, loading_chapter, loading)?
                    }
                    Path(filepath) => {
                        let file = OpenOptions::new().read(true).open(filepath)?;
                        loader.load_file(filename, file, loading_chapter, loading)?
                    }
                    Buf(buf) => loader.load_buf(filename, buf, loading_chapter, loading)?,
                };
                reading.chapter = book.current_chapter();
                let lines = book.lines();
                if lines.is_empty() {
                    return Err(anyhow!(EMPTY_CHAPTER_CONTENT));
                }
                if reading.line >= lines.len() {
                    reading.line = lines.len() - 1;
                }
                let chars = lines[reading.line].len();
                if reading.position >= chars {
                    reading.position = 0;
                }
                return Ok((book, reading));
            }
        }
        Err(anyhow!("Not support open book: {}", filename))
    }
}

impl Default for BookLoader {
    fn default() -> Self {
        let mut loaders: Vec<Box<dyn Loader>> = Vec::new();
        loaders.push(Box::new(TxtLoader::new()));
        loaders.push(Box::new(EpubLoader::new()));
        loaders.push(Box::new(HtmlLoader::new()));
        loaders.push(Box::new(HaodooLoader::new()));
        BookLoader { loaders }
    }
}

pub struct ChapterError {
    msg: String,
}

impl Debug for ChapterError {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        f.write_str(&format!("Chapter error: {}", self.msg))
    }
}

impl Display for ChapterError {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        f.write_str(&format!("Chapter error: {}", self.msg))
    }
}

impl Error for ChapterError {}

impl ChapterError {
    #[inline]
    pub fn new(msg: String) -> Self {
        ChapterError { msg }
    }

    #[inline]
    pub fn anyhow(msg: String) -> anyhow::Error {
        anyhow::Error::new(ChapterError::new(msg))
    }
}

fn find_pattern(
    line: &str,
    chars: usize,
    regex: &Regex,
    start_offset: usize,
    rev: bool,
) -> Option<Range<usize>> {
    let m = if rev {
        regex.find_iter(line).last()?.ok()?
    } else {
        regex.find_from_pos(line, 0).ok()??
    };
    let match_start = char_index_for_byte(line, chars, m.start()).unwrap();
    let match_end = char_index_for_byte(line, chars, m.end()).unwrap();
    Some(Range {
        start: match_start + start_offset,
        end: match_end + start_offset,
    })
}
