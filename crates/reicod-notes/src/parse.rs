//! Reading one note: links, tags and headings, skipping code.

use std::ops::Range;

/// `[[target#heading|label]]`, or `![[target]]` for an embed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Link {
    /// Note name or path as written, without `.md`: "Ideas", "projects/Ideas".
    pub target: String,
    pub heading: Option<String>,
    pub label: Option<String>,
    pub embed: bool,
    /// Byte range of the whole `[[...]]` in the text.
    pub range: Range<usize>,
    /// 0-based line.
    pub line: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Heading {
    pub level: usize,
    pub text: String,
    pub line: usize,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Note {
    pub links: Vec<Link>,
    /// Without `#`, in the order they appear, no repeats.
    pub tags: Vec<String>,
    pub headings: Vec<Heading>,
}

/// Reads links, tags (inline and from front matter) and headings. Text in code
/// blocks and `code spans` is skipped: `#include` in C isn't a tag.
pub fn parse(text: &str) -> Note {
    let mut note = Note::default();
    let mut fence: Option<&str> = None;
    let mut offset = 0;
    let mut lines = text.split_inclusive('\n').enumerate().peekable();

    // front matter: --- at the very top
    if text.starts_with("---") {
        let mut end = None;
        let mut fm_offset = 0;
        for (i, line) in text.split_inclusive('\n').enumerate() {
            fm_offset += line.len();
            if i > 0 && line.trim_end() == "---" {
                end = Some((i, fm_offset));
                break;
            }
        }
        if let Some((last, fm_end)) = end {
            for tag in front_matter_tags(&text[..fm_end]) {
                push_tag(&mut note.tags, tag);
            }
            while lines.peek().is_some_and(|(i, _)| *i <= last) {
                lines.next();
            }
            offset = fm_end;
        }
    }

    for (line_no, line) in lines {
        let start = offset;
        offset += line.len();
        let content = line.trim_end_matches(['\n', '\r']);
        let trimmed = content.trim_start();

        // fenced code: ``` or ~~~, closed by the same marker
        for marker in ["```", "~~~"] {
            if trimmed.starts_with(marker) {
                match fence {
                    None => fence = Some(marker),
                    Some(open) if open == marker => fence = None,
                    _ => {}
                }
            }
        }
        if fence.is_some() || trimmed.starts_with("```") || trimmed.starts_with("~~~") {
            continue;
        }
        // indented code
        if content.starts_with("    ") || content.starts_with('\t') {
            continue;
        }

        if let Some(heading) = heading(trimmed, line_no) {
            // links and tags can sit in a heading too, after the #'s
            let prefix = content.len() - trimmed.len() + heading.level;
            scan_line(&content[prefix..], start + prefix, line_no, &mut note);
            note.headings.push(heading);
            continue;
        }
        scan_line(content, start, line_no, &mut note);
    }
    note
}

fn heading(line: &str, line_no: usize) -> Option<Heading> {
    let level = line.chars().take_while(|&c| c == '#').count();
    if !(1..=6).contains(&level) {
        return None;
    }
    let rest = &line[level..];
    if !rest.is_empty() && !rest.starts_with(' ') {
        return None; // "#tag", not a heading
    }
    Some(Heading {
        level,
        text: rest.trim().trim_end_matches('#').trim_end().to_owned(),
        line: line_no,
    })
}

/// Links and tags on one line; `start` is the line's byte offset in the note.
fn scan_line(line: &str, start: usize, line_no: usize, note: &mut Note) {
    let bytes = line.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'`' => {
                // skip a code span: the same number of backticks closes it
                let ticks = bytes[i..].iter().take_while(|&&b| b == b'`').count();
                let marker = &line[i..i + ticks];
                match line[i + ticks..].find(marker) {
                    Some(end) => i += ticks + end + ticks,
                    None => i += ticks,
                }
            }
            b'[' if bytes.get(i + 1) == Some(&b'[') => {
                let embed = i > 0 && bytes[i - 1] == b'!';
                match line[i + 2..].find("]]") {
                    Some(end) => {
                        let inner = &line[i + 2..i + 2 + end];
                        let from = if embed { i - 1 } else { i };
                        let to = i + 2 + end + 2;
                        if let Some(link) = link(inner, embed, start + from..start + to, line_no) {
                            note.links.push(link);
                        }
                        i = to;
                    }
                    None => i += 2,
                }
            }
            b'#' => {
                let before = line[..i].chars().next_back();
                let starts_tag = before.is_none_or(|c| c.is_whitespace() || "([{,;".contains(c));
                let len = line[i + 1..]
                    .char_indices()
                    .find(|(_, c)| !is_tag_char(*c))
                    .map_or(line.len() - i - 1, |(n, _)| n);
                let tag = &line[i + 1..i + 1 + len];
                let tag = tag.trim_end_matches(['/', '-']);
                // "#1" or "#123" is an issue number, not a tag
                if starts_tag && !tag.is_empty() && !tag.chars().all(|c| c.is_ascii_digit()) {
                    push_tag(&mut note.tags, tag);
                }
                i += 1 + len.max(0);
            }
            _ => i += 1,
        }
    }
}

fn is_tag_char(c: char) -> bool {
    c.is_alphanumeric() || matches!(c, '_' | '-' | '/')
}

fn link(inner: &str, embed: bool, range: Range<usize>, line: usize) -> Option<Link> {
    let (target, label) = match inner.split_once('|') {
        Some((t, l)) => (t, Some(l.trim().to_owned()).filter(|l| !l.is_empty())),
        None => (inner, None),
    };
    let (target, heading) = match target.split_once('#') {
        Some((t, h)) => (t, Some(h.trim().to_owned()).filter(|h| !h.is_empty())),
        None => (target, None),
    };
    let target = target.trim();
    let target = target
        .strip_suffix(".md")
        .unwrap_or(target)
        .replace('\\', "/");
    // [[#Heading]] points inside the same note
    if target.is_empty() && heading.is_none() {
        return None;
    }
    Some(Link {
        target,
        heading,
        label,
        embed,
        range,
        line,
    })
}

fn push_tag(tags: &mut Vec<String>, tag: &str) {
    let tag = tag.trim().trim_start_matches('#');
    if !tag.is_empty() && !tags.iter().any(|t| t.eq_ignore_ascii_case(tag)) {
        tags.push(tag.to_owned());
    }
}

/// `tags: a, b`, `tags: [a, b]` or a `- a` list under `tags:` (also `tag:`).
fn front_matter_tags(block: &str) -> Vec<&str> {
    let mut tags = Vec::new();
    let mut in_list = false;
    for line in block.lines().skip(1) {
        let trimmed = line.trim();
        if in_list {
            if let Some(item) = trimmed.strip_prefix("- ") {
                tags.push(item.trim().trim_matches(['"', '\'']));
                continue;
            }
            in_list = false;
        }
        let Some((key, value)) = trimmed.split_once(':') else {
            continue;
        };
        if !matches!(key.trim(), "tags" | "tag") {
            continue;
        }
        let value = value.trim();
        if value.is_empty() {
            in_list = true;
            continue;
        }
        let value = value.trim_start_matches('[').trim_end_matches(']');
        tags.extend(
            value
                .split([',', ' '])
                .map(|t| t.trim().trim_matches(['"', '\'']))
                .filter(|t| !t.is_empty()),
        );
    }
    tags
}

#[cfg(test)]
mod tests {
    use super::*;

    fn targets(note: &Note) -> Vec<&str> {
        note.links.iter().map(|l| l.target.as_str()).collect()
    }

    #[test]
    fn wiki_links() {
        let text = "See [[Ideas]] and [[projects/Plan.md#Goals|the plan]], ![[diagram]].";
        let note = parse(text);
        assert_eq!(targets(&note), ["Ideas", "projects/Plan", "diagram"]);
        let plan = &note.links[1];
        assert_eq!(plan.heading.as_deref(), Some("Goals"));
        assert_eq!(plan.label.as_deref(), Some("the plan"));
        assert_eq!(
            &text[plan.range.clone()],
            "[[projects/Plan.md#Goals|the plan]]"
        );
        assert!(note.links[2].embed);
        assert_eq!(&text[note.links[2].range.clone()], "![[diagram]]");
    }

    #[test]
    fn tags_but_not_headings_or_numbers() {
        let note = parse("# Title\n#idea and #work/rust, issue #42, a#b\n## Next #later");
        assert_eq!(note.tags, ["idea", "work/rust", "later"]);
        assert_eq!(note.headings.len(), 2);
        assert_eq!(note.headings[0].text, "Title");
        assert_eq!(note.headings[1].level, 2);
        assert_eq!(note.headings[1].text, "Next #later");
    }

    #[test]
    fn code_is_skipped() {
        let note = parse(
            "Real [[A]] #yes\n```c\n#include <x>\n[[B]]\n```\n`[[C]] #no` and [[D]]\n    #indented",
        );
        assert_eq!(targets(&note), ["A", "D"]);
        assert_eq!(note.tags, ["yes"]);
    }

    #[test]
    fn unicode_and_lines() {
        let text = "Привет\nсм. [[Заметка]] #мысли";
        let note = parse(text);
        assert_eq!(note.links[0].line, 1);
        assert_eq!(&text[note.links[0].range.clone()], "[[Заметка]]");
        assert_eq!(note.tags, ["мысли"]);
    }

    #[test]
    fn front_matter() {
        let note = parse("---\ntitle: X\ntags: [rust, \"notes\"]\n---\n#rust again\n");
        assert_eq!(note.tags, ["rust", "notes"]);
        let note = parse("---\ntags:\n  - a\n  - b\n---\ntext");
        assert_eq!(note.tags, ["a", "b"]);
        // --- in the middle is a rule, not front matter
        let note = parse("text\n---\ntags: x\n---");
        assert!(note.tags.is_empty());
    }

    #[test]
    fn odd_links() {
        let note = parse("[[]] [[#Local]] [[unclosed");
        assert_eq!(note.links.len(), 1);
        assert_eq!(note.links[0].target, "");
        assert_eq!(note.links[0].heading.as_deref(), Some("Local"));
    }
}
