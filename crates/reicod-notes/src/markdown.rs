//! Markdown into blocks for the preview. Not all of CommonMark: the parts
//! notes use (headings, lists and tasks, quotes, code, tables, rules, links,
//! emphasis), read line by line, with every block remembering its source line
//! so the preview can follow the editor.

use std::ops::Range;

/// One run of text with its styles flattened into ranges, ready for a text
/// element: `text` is what's shown, without the `**` and `[[ ]]`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Inline {
    pub text: String,
    pub styles: Vec<(Range<usize>, Style)>,
    pub links: Vec<(Range<usize>, Target)>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Style {
    pub bold: bool,
    pub italic: bool,
    pub code: bool,
    pub strike: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Target {
    Url(String),
    /// `[[Note]]`
    Note(String),
    Tag(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Marker {
    Bullet,
    Number(u64),
    Task(bool),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Block {
    Heading {
        level: usize,
        inline: Inline,
        line: usize,
    },
    Paragraph {
        inline: Inline,
        line: usize,
    },
    Item {
        depth: usize,
        marker: Marker,
        inline: Inline,
        line: usize,
    },
    Quote {
        inline: Inline,
        line: usize,
    },
    Code {
        lang: String,
        text: String,
        line: usize,
    },
    Table {
        header: Vec<Inline>,
        rows: Vec<Vec<Inline>>,
        line: usize,
    },
    Rule {
        line: usize,
    },
}

impl Block {
    pub fn line(&self) -> usize {
        match self {
            Block::Heading { line, .. }
            | Block::Paragraph { line, .. }
            | Block::Item { line, .. }
            | Block::Quote { line, .. }
            | Block::Code { line, .. }
            | Block::Table { line, .. }
            | Block::Rule { line } => *line,
        }
    }
}

pub fn blocks(text: &str) -> Vec<Block> {
    let lines: Vec<&str> = text.lines().collect();
    let mut out = Vec::new();
    let mut i = 0;

    // front matter isn't shown
    if lines.first().is_some_and(|l| l.trim_end() == "---") {
        if let Some(end) = lines.iter().skip(1).position(|l| l.trim_end() == "---") {
            i = end + 2;
        }
    }

    while i < lines.len() {
        let line = lines[i];
        let trimmed = line.trim();
        if trimmed.is_empty() {
            i += 1;
            continue;
        }

        // ``` code
        if let Some(fence) = ["```", "~~~"].into_iter().find(|f| trimmed.starts_with(f)) {
            let lang = trimmed[3..].trim().to_owned();
            let start = i;
            let mut body = Vec::new();
            i += 1;
            while i < lines.len() && !lines[i].trim_start().starts_with(fence) {
                body.push(lines[i]);
                i += 1;
            }
            i += 1; // the closing fence
            out.push(Block::Code {
                lang,
                text: body.join("\n"),
                line: start,
            });
            continue;
        }

        // # heading
        let hashes = trimmed.chars().take_while(|&c| c == '#').count();
        if (1..=6).contains(&hashes)
            && trimmed[hashes..].starts_with([' ', '\t']) | (trimmed.len() == hashes)
        {
            let text = trimmed[hashes..].trim().trim_end_matches('#').trim_end();
            out.push(Block::Heading {
                level: hashes,
                inline: inline(text),
                line: i,
            });
            i += 1;
            continue;
        }

        // --- *** ___
        let rule_char = trimmed.chars().next().unwrap_or(' ');
        if "-*_".contains(rule_char)
            && trimmed
                .chars()
                .filter(|c| !c.is_whitespace())
                .all(|c| c == rule_char)
            && trimmed.chars().filter(|&c| c == rule_char).count() >= 3
        {
            out.push(Block::Rule { line: i });
            i += 1;
            continue;
        }

        // > quote (lines joined)
        if trimmed.starts_with('>') {
            let start = i;
            let mut parts = Vec::new();
            while i < lines.len() && lines[i].trim_start().starts_with('>') {
                parts.push(lines[i].trim_start()[1..].trim());
                i += 1;
            }
            out.push(Block::Quote {
                inline: inline(&parts.join(" ")),
                line: start,
            });
            continue;
        }

        // - item, 1. item, - [ ] task
        if let Some((depth, marker, rest)) = list_item(line) {
            // indented lines right below carry on the same item
            let start = i;
            let mut parts = vec![rest.trim()];
            i += 1;
            while i < lines.len() {
                let next = lines[i];
                let body = next.trim();
                if body.is_empty()
                    || !next.starts_with([' ', '\t'])
                    || list_item(next).is_some()
                    || body.starts_with("```")
                    || body.starts_with("~~~")
                {
                    break;
                }
                parts.push(body);
                i += 1;
            }
            out.push(Block::Item {
                depth,
                marker,
                inline: inline(&parts.join(" ")),
                line: start,
            });
            continue;
        }

        // | table |
        if trimmed.starts_with('|') && lines.get(i + 1).is_some_and(|l| is_table_rule(l)) {
            let start = i;
            let header = cells(trimmed);
            i += 2;
            let mut rows = Vec::new();
            while i < lines.len() && lines[i].trim().starts_with('|') {
                rows.push(cells(lines[i].trim()));
                i += 1;
            }
            out.push(Block::Table {
                header,
                rows,
                line: start,
            });
            continue;
        }

        // paragraph: until a blank line or another block starts
        let start = i;
        let mut parts = vec![trimmed];
        i += 1;
        while i < lines.len() {
            let next = lines[i].trim();
            if next.is_empty()
                || next.starts_with(['#', '>', '|'])
                || next.starts_with("```")
                || next.starts_with("~~~")
                || list_item(lines[i]).is_some()
            {
                break;
            }
            parts.push(next);
            i += 1;
        }
        out.push(Block::Paragraph {
            inline: inline(&parts.join(" ")),
            line: start,
        });
    }
    out
}

fn list_item(line: &str) -> Option<(usize, Marker, &str)> {
    let indent = line
        .chars()
        .take_while(|c| *c == ' ' || *c == '\t')
        .map(|c| if c == '\t' { 4 } else { 1 })
        .sum::<usize>();
    let rest = line.trim_start();
    let (marker, after) = if let Some(after) = rest
        .strip_prefix("- ")
        .or_else(|| rest.strip_prefix("* "))
        .or_else(|| rest.strip_prefix("+ "))
    {
        (Marker::Bullet, after)
    } else {
        let digits = rest.chars().take_while(char::is_ascii_digit).count();
        if digits == 0 || digits > 9 {
            return None;
        }
        let after = rest[digits..]
            .strip_prefix(". ")
            .or_else(|| rest[digits..].strip_prefix(") "))?;
        (Marker::Number(rest[..digits].parse().ok()?), after)
    };
    let (marker, after) = match marker {
        Marker::Bullet => {
            if let Some(after) = after.strip_prefix("[ ] ") {
                (Marker::Task(false), after)
            } else if let Some(after) = after
                .strip_prefix("[x] ")
                .or_else(|| after.strip_prefix("[X] "))
            {
                (Marker::Task(true), after)
            } else {
                (Marker::Bullet, after)
            }
        }
        other => (other, after),
    };
    Some((indent / 2, marker, after))
}

fn is_table_rule(line: &str) -> bool {
    let line = line.trim();
    line.starts_with('|')
        && line.contains('-')
        && line.chars().all(|c| matches!(c, '|' | '-' | ':' | ' '))
}

fn cells(line: &str) -> Vec<Inline> {
    line.trim_matches('|')
        .split('|')
        .map(|cell| inline(cell.trim()))
        .collect()
}

/// Emphasis, code, links and tags inside a line.
pub fn inline(text: &str) -> Inline {
    let mut out = Inline::default();
    push(text, Style::default(), &mut out);
    out
}

fn push(text: &str, style: Style, out: &mut Inline) {
    let mut rest = text;
    while !rest.is_empty() {
        // `code`
        if let Some(after) = rest.strip_prefix('`') {
            if let Some(end) = after.find('`') {
                let code = Style {
                    code: true,
                    ..style
                };
                emit(&after[..end], code, out);
                rest = &after[end + 1..];
                continue;
            }
        }
        // ![[embed]] and [[link|label]]
        let wiki = rest.strip_prefix("![[").or_else(|| rest.strip_prefix("[["));
        if let Some(after) = wiki {
            if let Some(end) = after.find("]]") {
                let inner = &after[..end];
                let (target, label) = inner.split_once('|').unwrap_or((inner, inner));
                // the #part stays: a code link needs its symbol
                let target = target.trim();
                let start = out.text.len();
                emit(label.trim(), style, out);
                out.links
                    .push((start..out.text.len(), Target::Note(target.to_owned())));
                rest = &after[end + 2..];
                continue;
            }
        }
        // [text](url) and ![alt](src)
        let md = rest.strip_prefix("![").or_else(|| rest.strip_prefix('['));
        if let Some(after) = md {
            if let Some(close) = after.find("](") {
                if let Some(end) = after[close + 2..].find(')') {
                    let label = &after[..close];
                    let url = &after[close + 2..close + 2 + end];
                    let start = out.text.len();
                    push(label, style, out);
                    out.links
                        .push((start..out.text.len(), Target::Url(url.trim().to_owned())));
                    rest = &after[close + 2 + end + 1..];
                    continue;
                }
            }
        }
        // **bold**, __bold__, ~~strike~~, *italic*, _italic_
        let mut matched = false;
        for (marker, apply) in [
            (
                "**",
                (|s: Style| Style { bold: true, ..s }) as fn(Style) -> Style,
            ),
            ("__", |s| Style { bold: true, ..s }),
            ("~~", |s| Style { strike: true, ..s }),
            ("*", |s| Style { italic: true, ..s }),
            ("_", |s| Style { italic: true, ..s }),
        ] {
            if let Some(after) = rest.strip_prefix(marker) {
                // "_" inside words (snake_case) isn't emphasis
                let in_word = marker.starts_with('_')
                    && out
                        .text
                        .chars()
                        .next_back()
                        .is_some_and(char::is_alphanumeric);
                let opens =
                    !in_word && !after.starts_with(char::is_whitespace) && !after.is_empty();
                let mut close = after.find(marker);
                // "***" closing "**...*": the bold ends at the last two
                if let Some(end) = close.as_mut() {
                    while marker.len() == 2 && after[*end + 2..].starts_with(&marker[..1]) {
                        *end += 1;
                    }
                }
                if marker == "_" {
                    // a closing "_" must not be followed by a letter either
                    close = after
                        .match_indices('_')
                        .map(|(n, _)| n)
                        .find(|&n| !after[n + 1..].starts_with(char::is_alphanumeric));
                }
                if let (true, Some(end)) = (opens, close) {
                    if end > 0 {
                        push(&after[..end], apply(style), out);
                        rest = &after[end + marker.len()..];
                        matched = true;
                        break;
                    }
                }
            }
        }
        if matched {
            continue;
        }
        // #tag at a word start
        if let Some(after) = rest.strip_prefix('#') {
            let at_word = out.text.is_empty() || out.text.ends_with([' ', '(', ',']);
            let len = after
                .char_indices()
                .find(|(_, c)| !(c.is_alphanumeric() || matches!(c, '_' | '-' | '/')))
                .map_or(after.len(), |(n, _)| n);
            if at_word && len > 0 && !after[..len].chars().all(|c| c.is_ascii_digit()) {
                let start = out.text.len();
                emit(&rest[..len + 1], style, out);
                out.links
                    .push((start..out.text.len(), Target::Tag(after[..len].to_owned())));
                rest = &after[len..];
                continue;
            }
        }
        // plain text up to the next special character
        let first = rest.chars().next().map_or(1, char::len_utf8);
        let next = rest[first..]
            .find(['`', '[', '!', '*', '_', '~', '#'])
            .map_or(rest.len(), |n| n + first);
        emit(&rest[..next], style, out);
        rest = &rest[next..];
    }
}

fn emit(text: &str, style: Style, out: &mut Inline) {
    if text.is_empty() {
        return;
    }
    let start = out.text.len();
    out.text.push_str(text);
    if style != Style::default() {
        // merge with the previous run when it has the same style
        if let Some((range, last)) = out.styles.last_mut() {
            if *last == style && range.end == start {
                range.end = out.text.len();
                return;
            }
        }
        out.styles.push((start..out.text.len(), style));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn emphasis_code_and_links() {
        let i = inline(
            "a **bold** and *it* `x*y` [[Note#H|label]] [site](https://x.dev) #tag snake_case_name",
        );
        assert_eq!(i.text, "a bold and it x*y label site #tag snake_case_name");
        let styled: Vec<_> = i
            .styles
            .iter()
            .map(|(r, s)| (&i.text[r.clone()], *s))
            .collect();
        assert_eq!(
            styled[0],
            (
                "bold",
                Style {
                    bold: true,
                    ..Default::default()
                }
            )
        );
        assert_eq!(
            styled[1],
            (
                "it",
                Style {
                    italic: true,
                    ..Default::default()
                }
            )
        );
        assert_eq!(
            styled[2],
            (
                "x*y",
                Style {
                    code: true,
                    ..Default::default()
                }
            )
        );
        let links: Vec<_> = i
            .links
            .iter()
            .map(|(r, t)| (&i.text[r.clone()], t.clone()))
            .collect();
        assert_eq!(links[0], ("label", Target::Note("Note#H".into())));
        assert_eq!(links[1], ("site", Target::Url("https://x.dev".into())));
        assert_eq!(links[2], ("#tag", Target::Tag("tag".into())));
        assert_eq!(links.len(), 3);
    }

    #[test]
    fn nested_and_unclosed() {
        let i = inline("**bold *both***");
        assert_eq!(i.text, "bold both");
        assert!(i.styles.iter().any(|(_, s)| s.bold && s.italic));
        assert_eq!(inline("2 * 3 and a ** b").text, "2 * 3 and a ** b");
        assert_eq!(inline("[[open").text, "[[open");
        assert_eq!(inline("Привет, **мир** #тег").text, "Привет, мир #тег");
    }

    #[test]
    fn items_go_on_over_indented_lines() {
        let b = blocks("- **Fixed** a long\n  line that wraps\n- next\n  - nested\nafter");
        assert_eq!(b.len(), 4);
        let Block::Item { inline, line, .. } = &b[0] else {
            panic!("{b:?}")
        };
        assert_eq!(*line, 0);
        assert!(format!("{inline:?}").contains("line that wraps"));
        assert!(matches!(&b[2], Block::Item { depth: 1, .. }));
        assert!(matches!(&b[3], Block::Paragraph { .. }));
    }

    #[test]
    fn blocks_with_lines() {
        let text = "---\ntags: [x]\n---\n# Title\n\nSome text\ncontinues.\n\n- one\n  - [x] done\n1. first\n> quoted\n\n```rust\nfn main() {}\n```\n---\n| a | b |\n|---|---|\n| 1 | 2 |";
        let b = blocks(text);
        assert!(matches!(
            &b[0],
            Block::Heading {
                level: 1,
                line: 3,
                ..
            }
        ));
        match &b[1] {
            Block::Paragraph { inline, line } => {
                assert_eq!(inline.text, "Some text continues.");
                assert_eq!(*line, 5);
            }
            other => panic!("{other:?}"),
        }
        assert!(matches!(
            &b[2],
            Block::Item {
                depth: 0,
                marker: Marker::Bullet,
                ..
            }
        ));
        assert!(matches!(
            &b[3],
            Block::Item {
                depth: 1,
                marker: Marker::Task(true),
                ..
            }
        ));
        assert!(matches!(
            &b[4],
            Block::Item {
                marker: Marker::Number(1),
                ..
            }
        ));
        assert!(matches!(&b[5], Block::Quote { .. }));
        match &b[6] {
            Block::Code { lang, text, .. } => {
                assert_eq!(lang, "rust");
                assert_eq!(text, "fn main() {}");
            }
            other => panic!("{other:?}"),
        }
        assert!(matches!(&b[7], Block::Rule { .. }));
        match &b[8] {
            Block::Table { header, rows, .. } => {
                assert_eq!(header.len(), 2);
                assert_eq!(rows[0][1].text, "2");
            }
            other => panic!("{other:?}"),
        }
        assert_eq!(b.len(), 9);
    }

    #[test]
    fn hashtag_heading_rule() {
        let b = blocks("#tag line\n# Real\n***");
        assert!(matches!(&b[0], Block::Paragraph { .. }));
        assert!(matches!(&b[1], Block::Heading { .. }));
        assert!(matches!(&b[2], Block::Rule { .. }));
    }
}
