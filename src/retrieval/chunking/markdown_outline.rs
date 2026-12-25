//! Finding the sections and top-level blocks of a Markdown body.

use std::ops::Range;

use pulldown_cmark::{Event, HeadingLevel, OffsetIter, Options, Parser, Tag, TagEnd};

/// The text from one heading up to the next one.
#[derive(Debug, Default)]
pub(super) struct Section {
    pub(super) heading_path: Vec<String>,
    pub(super) range: Range<usize>,
    /// Adjoining ranges that together cover `range`, one per top-level block.
    pub(super) blocks: Vec<Range<usize>>,
}

#[derive(Default)]
struct OutlineBuilder {
    sections: Vec<Section>,
    current: Section,
    block_start: usize,
    open_headings: Vec<(HeadingLevel, String)>,
    title: Option<String>,
}

impl OutlineBuilder {
    fn end_block(&mut self, end: usize) {
        if end > self.block_start {
            self.current.blocks.push(self.block_start..end);
            self.current.range.end = end;
            self.block_start = end;
        }
    }

    fn start_section(&mut self, start: usize) {
        let next: Section = Section {
            range: start..start,
            ..Section::default()
        };
        self.sections
            .push(std::mem::replace(&mut self.current, next));
    }

    fn end_heading(&mut self, level: HeadingLevel, max_title_chars: usize) {
        let title: String = self.title.take().unwrap_or_default();
        let title: String = title.trim().chars().take(max_title_chars).collect();
        self.open_headings
            .retain(|(open_level, _): &(HeadingLevel, String)| -> bool { *open_level < level });
        self.open_headings.push((level, title));
        self.current.heading_path = self
            .open_headings
            .iter()
            .filter(|(_, title): &&(HeadingLevel, String)| -> bool { !title.is_empty() })
            .map(|(_, title): &(HeadingLevel, String)| -> String { title.clone() })
            .collect();
    }

    fn add_title_text(&mut self, event: &Event) {
        let Some(title): Option<&mut String> = self.title.as_mut() else {
            return;
        };
        match event {
            Event::Text(text) | Event::Code(text) => title.push_str(text),
            Event::SoftBreak | Event::HardBreak => title.push(' '),
            _ => {}
        }
    }
}

/// Moves a position back over the indentation of its line.
fn line_start(body: &str, position: usize) -> usize {
    let before: &str = body[..position].trim_end_matches([' ', '\t']);
    if before.is_empty() || before.ends_with(['\n', '\r']) {
        before.len()
    } else {
        position
    }
}

/// The length of the front matter that opens `body`, or 0. Its closing line would otherwise turn
/// the text above it into a heading. It is looked for only there: further down, `---` is a rule,
/// and reading a metadata block would hide the headings after it.
fn front_matter_len(body: &str) -> usize {
    let mut events: OffsetIter =
        Parser::new_ext(body, Options::ENABLE_YAML_STYLE_METADATA_BLOCKS).into_offset_iter();
    match events.next() {
        Some((Event::Start(Tag::MetadataBlock(_)), range)) if range.start == 0 => range.end,
        _ => 0,
    }
}

/// Splits `body` into sections. Only headings outside block quotes and lists start one, as other
/// headings do not structure the document.
pub(super) fn outline(body: &str, max_title_chars: usize) -> Vec<Section> {
    let mut builder: OutlineBuilder = OutlineBuilder::default();
    let mut depth: usize = 0_usize;
    let text_start: usize = front_matter_len(body);
    let events = Parser::new(&body[text_start..]).into_offset_iter().map(
        |(event, range): (Event, Range<usize>)| -> (Event, Range<usize>) {
            (event, range.start + text_start..range.end + text_start)
        },
    );
    for (event, range) in events {
        if depth == 0 && matches!(event, Event::Start(_) | Event::Rule) {
            let start: usize = line_start(body, range.start);
            builder.end_block(start);
            if matches!(event, Event::Start(Tag::Heading { .. })) {
                builder.start_section(start);
                builder.title = Some(String::new());
            }
        }
        match event {
            Event::Start(_) => depth += 1,
            Event::End(tag) => {
                depth = depth.saturating_sub(1);
                if let (0, TagEnd::Heading(level)) = (depth, tag) {
                    builder.end_heading(level, max_title_chars);
                }
            }
            _ => builder.add_title_text(&event),
        }
    }
    builder.end_block(body.len());
    builder.start_section(body.len());
    builder.sections
}
