//! Find and replace within a buffer. Ranges are in chars, like the rest of the editor.

use std::ops::Range;

use regex::{Regex, RegexBuilder};
use ropey::Rope;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SearchQuery {
    pub text: String,
    pub case_sensitive: bool,
    pub whole_word: bool,
    pub regex: bool,
}

/// A query ready to run. Building it fails on a bad regex.
#[derive(Debug, Clone)]
pub struct Search {
    regex: Regex,
    is_regex: bool,
}

/// Stops a search like `.` in a huge file from eating all the memory.
pub const MAX_MATCHES: usize = 100_000;

impl SearchQuery {
    pub fn build(&self) -> Result<Option<Search>, regex::Error> {
        if self.text.is_empty() {
            return Ok(None);
        }
        let mut pattern = if self.regex {
            self.text.clone()
        } else {
            regex::escape(&self.text)
        };
        if self.whole_word {
            pattern = format!(r"\b(?:{pattern})\b");
        }
        let regex = RegexBuilder::new(&pattern)
            .case_insensitive(!self.case_sensitive)
            .multi_line(true)
            .build()?;
        Ok(Some(Search {
            regex,
            is_regex: self.regex,
        }))
    }
}

impl Search {
    pub fn find_all(&self, rope: &Rope) -> Vec<Range<usize>> {
        let text = rope.to_string();
        let mut matches = Vec::new();
        // walk bytes -> chars once instead of converting every match from scratch
        let mut byte = 0;
        let mut char_ix = 0;
        let mut to_char = |target: usize| {
            char_ix += text[byte..target].chars().count();
            byte = target;
            char_ix
        };
        for m in self.regex.find_iter(&text) {
            if m.is_empty() {
                continue;
            }
            let start = to_char(m.start());
            let end = to_char(m.end());
            matches.push(start..end);
            if matches.len() == MAX_MATCHES {
                break;
            }
        }
        matches
    }

    /// What replaces `matched`. In regex mode `$1` and `${name}` refer to groups.
    pub fn replacement(&self, matched: &str, replace_with: &str) -> String {
        if !self.is_regex {
            return replace_with.to_owned();
        }
        match self.regex.captures(matched) {
            Some(caps) => {
                let mut out = String::new();
                caps.expand(replace_with, &mut out);
                out
            }
            None => replace_with.to_owned(),
        }
    }
}

/// Index of the first match at or after `pos`, wrapping to the start.
/// With `wrap` off there's nothing after the last match.
pub fn next_match(matches: &[Range<usize>], pos: usize, wrap: bool) -> Option<usize> {
    if matches.is_empty() {
        return None;
    }
    let ix = matches.partition_point(|m| m.start < pos);
    if ix == matches.len() && !wrap {
        return None;
    }
    Some(ix % matches.len())
}

/// Index of the last match that starts before `pos`, wrapping to the end.
pub fn prev_match(matches: &[Range<usize>], pos: usize, wrap: bool) -> Option<usize> {
    if matches.is_empty() {
        return None;
    }
    match matches.partition_point(|m| m.start < pos) {
        0 if wrap => Some(matches.len() - 1),
        0 => None,
        ix => Some(ix - 1),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn find(query: SearchQuery, text: &str) -> Vec<Range<usize>> {
        query
            .build()
            .unwrap()
            .map(|s| s.find_all(&Rope::from_str(text)))
            .unwrap_or_default()
    }

    fn q(text: &str) -> SearchQuery {
        SearchQuery {
            text: text.into(),
            ..Default::default()
        }
    }

    #[test]
    fn plain_text_is_not_a_regex() {
        assert_eq!(find(q("a.b"), "a.b axb"), vec![0..3]);
        assert!(find(q(""), "abc").is_empty());
    }

    #[test]
    fn ranges_are_in_chars() {
        assert_eq!(find(q("мир"), "привет, мир! мир"), vec![8..11, 13..16]);
    }

    #[test]
    fn case_and_whole_word() {
        assert_eq!(find(q("foo"), "Foo foobar"), vec![0..3, 4..7]);
        let case = SearchQuery {
            case_sensitive: true,
            ..q("foo")
        };
        assert_eq!(find(case, "Foo foobar"), vec![4..7]);
        let word = SearchQuery {
            whole_word: true,
            ..q("foo")
        };
        assert_eq!(find(word, "Foo foobar foo_x foo."), vec![0..3, 17..20]);
    }

    #[test]
    fn regex_with_groups() {
        let query = SearchQuery {
            regex: true,
            ..q(r"(\w+)=(\d+)")
        };
        assert!(SearchQuery {
            regex: true,
            ..q("(")
        }
        .build()
        .is_err());
        let search = query.build().unwrap().unwrap();
        let rope = Rope::from_str("a=1, bb=22");
        let matches = search.find_all(&rope);
        assert_eq!(matches, vec![0..3, 5..10]);
        assert_eq!(search.replacement("bb=22", "$2:$1"), "22:bb");
        assert_eq!(
            find(
                SearchQuery {
                    regex: true,
                    ..q("^x")
                },
                "x\nx"
            ),
            vec![0..1, 2..3]
        );
    }

    #[test]
    fn next_and_prev_wrap() {
        let m = vec![2..3, 5..6, 9..10];
        assert_eq!(next_match(&m, 0, true), Some(0));
        assert_eq!(next_match(&m, 3, true), Some(1));
        assert_eq!(next_match(&m, 10, true), Some(0));
        assert_eq!(prev_match(&m, 5, true), Some(0));
        assert_eq!(prev_match(&m, 2, true), Some(2));
        // without wrapping the ends are ends
        assert_eq!(next_match(&m, 10, false), None);
        assert_eq!(prev_match(&m, 0, false), None);
        assert_eq!(next_match(&m, 3, false), Some(1));
        assert_eq!(next_match(&[], 0, true), None);
    }
}
