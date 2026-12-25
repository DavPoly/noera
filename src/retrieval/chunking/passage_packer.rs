//! Cutting a section into pieces and packing neighbouring pieces up to the limit.

use std::ops::Range;

use super::markdown_outline::Section;

/// What a piece that is too long is cut into next.
#[derive(Clone, Copy)]
enum Cut {
    Lines,
    Words,
    Characters,
}

/// The number of bytes taken by the blank lines at the start of `text`.
fn blank_lines_len(text: &str) -> usize {
    let indent_end: usize = text.len() - text.trim_start().len();
    text[..indent_end]
        .rfind('\n')
        .map_or(0, |newline: usize| -> usize { newline + 1 })
}

/// Collects adjoining pieces of one section into passage texts.
pub(super) struct Packer<'body> {
    body: &'body str,
    max_chars: usize,
    /// Byte range of the passage being built, without its trailing whitespace.
    open: Option<Range<usize>>,
    /// Characters from the start of `open` up to the last piece taken, whitespace included.
    open_chars: usize,
    passages: Vec<&'body str>,
}

impl<'body> Packer<'body> {
    /// `max_chars` must be at least 1.
    pub(super) fn new(body: &'body str, max_chars: usize) -> Self {
        Self {
            body,
            max_chars,
            open: None,
            open_chars: 0,
            passages: Vec::new(),
        }
    }

    /// Returns the passage texts of `section`, preferring to cut between blocks, then lines,
    /// then words, then characters.
    pub(super) fn pack(&mut self, section: &Section) -> Vec<&'body str> {
        if self.fits(&section.range) {
            self.take(section.range.clone());
        } else {
            for block in &section.blocks {
                self.add(block.clone(), Cut::Lines);
            }
        }
        self.close();
        std::mem::take(&mut self.passages)
    }

    fn fits(&self, range: &Range<usize>) -> bool {
        let text: &str = &self.body[range.clone()];
        text[blank_lines_len(text)..].trim_end().chars().count() <= self.max_chars
    }

    fn add(&mut self, range: Range<usize>, cut: Cut) {
        if self.fits(&range) {
            self.take(range);
            return;
        }
        let body: &str = self.body;
        let text: &str = &body[range.clone()];
        let mut start: usize = range.start;
        match cut {
            Cut::Lines => {
                for line in text.split_inclusive('\n') {
                    self.add(start..start + line.len(), Cut::Words);
                    start += line.len();
                }
            }
            Cut::Words => {
                for word in text.split_inclusive(char::is_whitespace) {
                    self.add(start..start + word.len(), Cut::Characters);
                    start += word.len();
                }
            }
            Cut::Characters => {
                for (offset, _) in text
                    .char_indices()
                    .skip(self.max_chars)
                    .step_by(self.max_chars)
                {
                    self.take(start..range.start + offset);
                    start = range.start + offset;
                }
                self.take(start..range.end);
            }
        }
    }

    /// Appends a piece that fits on its own, starting a new passage when it does not fit the open
    /// one.
    fn take(&mut self, range: Range<usize>) {
        let text: &str = &self.body[range.clone()];
        let kept: &str = text.trim_end();
        if kept.is_empty() {
            if self.open.is_some() {
                self.open_chars += text.chars().count();
            }
            return;
        }
        let end: usize = range.start + kept.len();
        let fits_open: bool = self.open_chars + kept.chars().count() <= self.max_chars;
        if let Some(open) = self
            .open
            .as_mut()
            .filter(|_: &&mut Range<usize>| -> bool { fits_open })
        {
            open.end = end;
            self.open_chars += text.chars().count();
        } else {
            self.close();
            let skipped: usize = blank_lines_len(text);
            self.open = Some(range.start + skipped..end);
            self.open_chars = text[skipped..].chars().count();
        }
    }

    fn close(&mut self) {
        if let Some(open) = self.open.take() {
            self.passages.push(&self.body[open]);
        }
        self.open_chars = 0;
    }
}
