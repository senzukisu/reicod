use std::ops::Range;

/// Highlight names a theme can style. Captures are mapped to the longest
/// matching prefix: `@function.method.call` -> `function.method`.
pub const HIGHLIGHT_NAMES: &[&str] = &[
    "attribute",
    "boolean",
    "comment",
    "comment.doc",
    "constant",
    "constant.builtin",
    "constructor",
    "embedded",
    "escape",
    "function",
    "function.builtin",
    "function.macro",
    "function.method",
    "keyword",
    "label",
    "link",
    "module",
    "number",
    "operator",
    "property",
    "punctuation",
    "punctuation.bracket",
    "punctuation.delimiter",
    "punctuation.special",
    "string",
    "string.special",
    "tag",
    "title",
    "type",
    "type.builtin",
    "variable",
    "variable.builtin",
    "variable.parameter",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct HighlightId(pub u16);

impl HighlightId {
    pub fn name(self) -> &'static str {
        HIGHLIGHT_NAMES[self.0 as usize]
    }

    pub fn from_name(name: &str) -> Option<Self> {
        // older nvim-style names used by some grammar queries
        const ALIASES: &[(&str, &str)] = &[
            ("conditional", "keyword"),
            ("repeat", "keyword"),
            ("storageclass", "keyword"),
            ("include", "keyword"),
            ("exception", "keyword"),
            ("preproc", "keyword"),
            ("method", "function.method"),
            ("parameter", "variable.parameter"),
            ("field", "property"),
            ("namespace", "module"),
            ("float", "number"),
            ("character.special", "escape"),
            ("character", "string"),
            ("delimiter", "punctuation.delimiter"),
            ("text.title", "title"),
            ("markup.heading", "title"),
            ("text.literal", "string"),
            ("markup.raw", "string"),
            ("text.uri", "link"),
            ("text.reference", "link"),
            ("markup.link", "link"),
        ];
        let is_or_under = |name: &str, prefix: &str| {
            name == prefix
                || name
                    .strip_prefix(prefix)
                    .is_some_and(|rest| rest.starts_with('.'))
        };
        let name = ALIASES
            .iter()
            .find(|(alias, _)| is_or_under(name, alias))
            .map_or(name, |(_, target)| target);
        let mut best: Option<(usize, usize)> = None;
        for (i, known) in HIGHLIGHT_NAMES.iter().enumerate() {
            let matches = is_or_under(name, known);
            if matches && best.is_none_or(|(_, len)| known.len() > len) {
                best = Some((i, known.len()));
            }
        }
        best.map(|(i, _)| Self(i as u16))
    }
}

/// Capture index of a query -> highlight.
#[derive(Debug)]
pub(crate) struct HighlightMap(Vec<Option<HighlightId>>);

impl HighlightMap {
    pub fn new(capture_names: &[&str]) -> Self {
        Self(
            capture_names
                .iter()
                .map(|n| HighlightId::from_name(n))
                .collect(),
        )
    }

    pub fn get(&self, capture: u32) -> Option<HighlightId> {
        self.0.get(capture as usize).copied().flatten()
    }
}

/// A highlighted byte range of the buffer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Highlight {
    pub range: Range<usize>,
    pub id: HighlightId,
}

/// Turns overlapping captures into flat, sorted spans. A smaller node wins over
/// the node it's nested in; for the same node the first pattern wins, which is
/// what the queries shipped with grammars expect.
pub(crate) struct Flattener {
    start: usize,
    /// (node length, highlight) per byte.
    owners: Vec<Option<(usize, HighlightId)>>,
}

impl Flattener {
    pub fn new(range: Range<usize>) -> Self {
        Self {
            start: range.start,
            owners: vec![None; range.len()],
        }
    }

    pub fn add(&mut self, node: Range<usize>, id: HighlightId) {
        let len = node.len();
        let from = node.start.max(self.start) - self.start;
        let to = (node.end.max(self.start) - self.start).min(self.owners.len());
        for owner in &mut self.owners[from.min(to)..to] {
            if owner.is_none_or(|(owner_len, _)| len < owner_len) {
                *owner = Some((len, id));
            }
        }
    }

    pub fn finish(self) -> Vec<Highlight> {
        let mut spans: Vec<Highlight> = Vec::new();
        for (i, owner) in self.owners.into_iter().enumerate() {
            let Some((_, id)) = owner else { continue };
            let byte = self.start + i;
            match spans.last_mut() {
                Some(last) if last.id == id && last.range.end == byte => last.range.end += 1,
                _ => spans.push(Highlight {
                    range: byte..byte + 1,
                    id,
                }),
            }
        }
        spans
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn id(name: &str) -> HighlightId {
        HighlightId::from_name(name).unwrap()
    }

    #[test]
    fn maps_capture_names_by_longest_prefix() {
        assert_eq!(id("function.method.call").name(), "function.method");
        assert_eq!(id("function.call").name(), "function");
        assert_eq!(id("keyword").name(), "keyword");
        assert_eq!(HighlightId::from_name("keywordish"), None);
        assert_eq!(HighlightId::from_name("spell"), None);
        assert_eq!(id("repeat").name(), "keyword");
        assert_eq!(id("markup.heading.1").name(), "title");
    }

    #[test]
    fn nested_node_wins_same_node_keeps_first() {
        let mut flat = Flattener::new(0..10);
        flat.add(0..10, id("string"));
        flat.add(3..5, id("escape"));
        flat.add(3..5, id("keyword")); // same node, later pattern
        assert_eq!(
            flat.finish(),
            vec![
                Highlight {
                    range: 0..3,
                    id: id("string")
                },
                Highlight {
                    range: 3..5,
                    id: id("escape")
                },
                Highlight {
                    range: 5..10,
                    id: id("string")
                },
            ]
        );
    }

    #[test]
    fn clips_to_requested_range() {
        let mut flat = Flattener::new(5..8);
        flat.add(0..6, id("comment"));
        flat.add(7..20, id("number"));
        flat.add(20..30, id("string"));
        assert_eq!(
            flat.finish(),
            vec![
                Highlight {
                    range: 5..6,
                    id: id("comment")
                },
                Highlight {
                    range: 7..8,
                    id: id("number")
                },
            ]
        );
    }
}
