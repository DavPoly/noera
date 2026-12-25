//! Turning a Markdown body into passages.

use std::ops::Range;

use text_splitter::{Characters, MarkdownSplitter, TextSplitter};

use super::markdown_outline::{line_start, outline};
use super::passage_model::Passage;

/// Splits a Markdown body into passages of at most `max_chars` characters.
///
/// A passage starts at each heading that is not inside a block quote or list. A longer section is
/// cut by [`MarkdownSplitter`], which keeps the largest Markdown and Unicode units that fit.
/// Contents are slices of `body` in order, none of them blank, and together they hold all its
/// non-whitespace text.
///
/// A passage that begins a source line keeps the spaces and tabs before it, unless they alone
/// reach `max_chars`.
///
/// A `max_chars` of 0 allows no text at all, so it returns no passages.
///
/// ```
/// use noera::retrieval::chunking::passage_model::Passage;
/// use noera::retrieval::chunking::split_markdown;
///
/// let passages: Vec<Passage> = split_markdown("# Trip\n\n## Food\n\nRamen.", 100);
/// assert_eq!(passages[1].heading_path, ["Trip", "Food"]);
/// assert_eq!(passages[1].content, "## Food\n\nRamen.");
/// ```
#[must_use]
pub fn split_markdown(body: &str, max_chars: usize) -> Vec<Passage> {
    if max_chars == 0 {
        return Vec::new();
    }
    let splitter: MarkdownSplitter<Characters> = MarkdownSplitter::new(max_chars);
    let mut passages: Vec<Passage> = Vec::new();
    for section in outline(body, max_chars) {
        for content in cut(&splitter, &body[section.range], max_chars) {
            let heading_path: Vec<String> = section.heading_path.clone();
            passages.push(Passage {
                heading_path,
                content: content.to_owned(),
            });
        }
    }
    passages
}

/// Returns the passage texts of one section: all of it when it fits, else the splitter's chunks.
fn cut<'body>(
    splitter: &MarkdownSplitter<Characters>,
    section: &'body str,
    max_chars: usize,
) -> Vec<&'body str> {
    let (_, whole): (usize, &str) = without_blank_edges(section);
    if whole.is_empty() {
        Vec::new()
    } else if whole.chars().count() <= max_chars {
        vec![whole]
    } else {
        let mut cutter: SectionCutter = SectionCutter {
            splitter,
            section,
            max_chars,
            pieces: Vec::new(),
        };
        cutter.add_chunks(0..section.len());
        cutter.pieces
    }
}

/// Cuts a long section, giving each piece that begins a line its indentation.
struct SectionCutter<'body, 'splitter> {
    splitter: &'splitter MarkdownSplitter<Characters>,
    section: &'body str,
    max_chars: usize,
    pieces: Vec<&'body str>,
}

impl SectionCutter<'_, '_> {
    fn add_chunks(&mut self, range: Range<usize>) {
        let splitter: &MarkdownSplitter<Characters> = self.splitter;
        let text: &str = &self.section[range.clone()];
        for (chunk_start, chunk) in splitter.chunk_indices(text) {
            let (blank_len, chunk): (usize, &str) = without_blank_edges(chunk);
            let start: usize = range.start + chunk_start + blank_len;
            self.add_chunk(start..start + chunk.len());
        }
    }

    /// Adds one chunk. The splitter trims the indentation off some chunks, so a chunk may no
    /// longer fit once it is back. It is then cut again, leaving room for the indentation.
    fn add_chunk(&mut self, range: Range<usize>) {
        let section: &str = self.section;
        let indented_start: usize = line_start(section, range.start);
        let indent_len: usize = range.start - indented_start;
        if indent_len >= self.max_chars {
            self.pieces.push(&section[range]);
            return;
        }
        let indented: &str = &section[indented_start..range.end];
        if indented.chars().count() <= self.max_chars {
            self.pieces.push(indented);
            return;
        }
        // Cuts at lines before words, so a list marker stays with its text.
        let narrower: TextSplitter<Characters> = TextSplitter::new(self.max_chars - indent_len);
        if let Some((_, first)) = narrower.chunk_indices(&section[range.clone()]).next() {
            let first_end: usize = range.start + first.len();
            self.pieces.push(&section[indented_start..first_end]);
            self.add_chunks(first_end..range.end);
        }
    }
}

/// Drops the blank lines before `text` and the whitespace after it, keeping the indentation.
/// Also returns the number of bytes dropped from the front.
fn without_blank_edges(text: &str) -> (usize, &str) {
    let indent_end: usize = text.len() - text.trim_start().len();
    let start: usize = text[..indent_end]
        .rfind(['\n', '\r'])
        .map_or(0, |newline: usize| -> usize { newline + 1 });
    (start, text[start..].trim_end())
}

#[cfg(test)]
mod tests {
    use super::*;

    const TRICKY_BODIES: &[&str] = &[
        "",
        " \n\t\n",
        "plain text",
        "intro\n\n# One\n\ntext\n\n## Two\n\n### Three\n\n# Four",
        "Setext\n===\n\nbody\n\nSecond\nline\n---\nmore",
        "```\n# not a heading\n\n\n```\n\n    indented code\n    more\n",
        "> # quoted\n> text\n\n- # listed\n  item\n\n1. one\n2. two",
        "# Über café 🎉\r\n\r\nnaïve façade\r\n日本語のテキストです。\r\n",
        "  # indented heading\n   text after\u{a0}a no-break space\u{3000}and wide one",
        "[ref]: http://example.com\n\n<div>\n# html\n</div>\n\n---\n\n| a | b |\n|---|---|",
        "#\n\nempty heading\n\n## \n\nx",
        "old\rmac\r# endings\r",
        "Supercalifragilisticexpialidocious e\u{301}e\u{301} 👨\u{200d}👩\u{200d}👧 🇳🇱",
        "- one item\r\n- two item\r\n  \r\n  - nested\r\n\r\n```\r\nlet a;\r\n\r\n    let b;\r\n```",
        "```\nfn f() {\n    if x {\n        deeper();\n    }\n}\n```",
        "- top\n    - second level item\n        - third\n\t- tabbed",
    ];

    fn visible(text: &str) -> String {
        text.chars()
            .filter(|character: &char| -> bool { !character.is_whitespace() })
            .collect()
    }

    fn assert_invariants(body: &str, max_chars: usize) {
        let passages: Vec<Passage> = split_markdown(body, max_chars);
        let mut rest: &str = body;
        for passage in &passages {
            let content: &str = passage.content.as_str();
            assert!(
                !content.trim().is_empty(),
                "blank passage for {body:?} at {max_chars}"
            );
            assert!(
                content.chars().count() <= max_chars,
                "{content:?} exceeds {max_chars}"
            );
            let found: Option<usize> = rest.find(content);
            assert!(found.is_some(), "{content:?} is out of order in {body:?}");
            let start: usize = body.len() - rest.len() + found.unwrap_or_default();
            let lost_indent_len: usize = start - line_start(body, start);
            assert!(
                lost_indent_len == 0 || lost_indent_len >= max_chars,
                "{content:?} lost its indentation in {body:?} at {max_chars}"
            );
            rest = &rest[found.unwrap_or_default() + content.len()..];
        }
        let joined: String = passages
            .iter()
            .map(|passage: &Passage| -> String { visible(&passage.content) })
            .collect();
        assert_eq!(
            joined,
            visible(body),
            "text lost or repeated at {max_chars}"
        );
    }

    fn contents(body: &str, max_chars: usize) -> Vec<String> {
        split_markdown(body, max_chars)
            .into_iter()
            .map(|passage: Passage| -> String { passage.content })
            .collect()
    }

    fn paths(body: &str) -> Vec<Vec<String>> {
        split_markdown(body, 1000)
            .into_iter()
            .map(|passage: Passage| -> Vec<String> { passage.heading_path })
            .collect()
    }

    #[test]
    fn keeps_the_invariants_at_every_limit() {
        for body in TRICKY_BODIES {
            for max_chars in 1..=40 {
                assert_invariants(body, max_chars);
            }
        }
    }

    #[test]
    fn keeps_the_invariants_for_generated_bodies() {
        const PARTS: &[&str] = &[
            "a", "word", "é", "🎉", " ", "  ", "    ", "\n", "\r\n", "\t", "# ", "## ", "===",
            "---", "> ", "- ", "```", "`", "*", "[", "](", "<", "|",
        ];
        let mut state: usize = 7_usize;
        for _ in 0..2000 {
            let mut body: String = String::new();
            for _ in 0..60 {
                state = state.wrapping_mul(1_103_515_245).wrapping_add(12_345) % (1 << 31);
                body.push_str(PARTS[(state >> 16) % PARTS.len()]);
            }
            assert_invariants(&body, 1 + state % 30);
        }
    }

    #[test]
    fn starts_a_passage_at_each_heading_with_its_path() {
        let body: &str = "intro\n# A\ntext\n## B *bold* `code`\n### C\nD\nE\n---\n# F";

        let expected: [&[&str]; 6] = [
            &[],
            &["A"],
            &["A", "B bold code"],
            &["A", "B bold code", "C"],
            &["A", "D E"],
            &["F"],
        ];
        assert_eq!(paths(body), expected);
        assert_eq!(contents(body, 1000)[4], "D\nE\n---");
    }

    #[test]
    fn reads_front_matter_as_text_rather_than_a_heading() {
        let body: &str = "---\ntitle: Trip\n# comment\n---\n\n# Food\n\nRamen.";

        assert_eq!(
            contents(body, 1000),
            ["---\ntitle: Trip\n# comment\n---", "# Food\n\nRamen."]
        );
        assert_eq!(paths(body), [vec![], vec!["Food".to_owned()]]);
        for max_chars in 1..=40 {
            assert_invariants(body, max_chars);
        }
    }

    #[test]
    fn keeps_a_heading_that_follows_a_rule() {
        let body: &str = "text\n\n---\n## Food\n\nRamen.\n\n---";

        assert_eq!(paths(body), [vec![], vec!["Food".to_owned()]]);
    }

    #[test]
    fn ignores_headings_in_code_quotes_and_lists() {
        let body: &str = "```\n# code\n```\n\n> # quote\n\n- # item";

        assert_eq!(contents(body, 1000), [body]);
        assert_eq!(paths(body), [Vec::<String>::new()]);
    }

    #[test]
    fn cuts_between_blocks_before_lines() {
        let body: &str = "one two\n\nthree\nfour";

        assert_eq!(contents(body, 12), ["one two", "three\nfour"]);
    }

    #[test]
    fn cuts_a_long_block_at_lines_then_words_then_characters() {
        assert_eq!(contents("ab\ncd\nef", 5), ["ab\ncd", "ef"]);
        assert_eq!(contents("ab cd ef", 5), ["ab cd", "ef"]);
        assert_eq!(contents("ab ééééééé", 3), ["ab", "ééé", "ééé", "é"]);
    }

    #[test]
    fn cuts_at_sentences_before_words() {
        let body: &str = "This is one. This is two. And three is here.";

        assert_eq!(
            contents(body, 30),
            ["This is one. This is two.", "And three is here."]
        );
    }

    #[test]
    fn keeps_the_indentation_of_code() {
        let body: &str = "text\n\n    let a;\n    let b;";

        assert_eq!(contents(body, 22), ["text", "    let a;\n    let b;"]);
    }

    #[test]
    fn keeps_the_indentation_of_each_line_cut_from_a_code_block() {
        let body: &str = "```\nfn f() {\n    one();\n        two();\n}\n```";

        assert_eq!(
            contents(body, 14),
            ["```", "fn f() {", "    one();", "        two();", "}\n```"]
        );
    }

    #[test]
    fn keeps_the_indentation_of_each_item_cut_from_a_nested_list() {
        let body: &str = "- first\n  - second\n    - third";

        assert_eq!(contents(body, 12), ["- first", "  - second", "    - third"]);
    }

    #[test]
    fn cuts_an_indented_line_again_to_make_room_for_its_indentation() {
        let body: &str = "- first\n    - ab cd";

        assert_eq!(contents(body, 8), ["- first", "    - ab", "cd"]);
    }

    #[test]
    fn drops_an_indentation_that_fills_the_limit() {
        assert_eq!(contents("abcd\n\n    efgh", 4), ["abcd", "efgh"]);
    }

    #[test]
    fn returns_nothing_when_no_character_is_allowed() {
        assert!(split_markdown("text", 0).is_empty());
    }

    #[test]
    fn cuts_a_heading_title_to_the_limit() {
        let passages: Vec<Passage> = split_markdown("# abcdefgh", 4);

        assert!(
            passages
                .iter()
                .all(|passage: &Passage| -> bool { passage.heading_path == ["abcd"] })
        );
    }

    #[test]
    fn handles_large_adversarial_bodies() {
        for part in ["a ", "x", " \n", "# h\n", "> ", "[", "*a_ ", "- a\n"] {
            assert_invariants(&part.repeat(2_000), 1);
            assert_invariants(&part.repeat(20_000), 500);
        }
    }
}
