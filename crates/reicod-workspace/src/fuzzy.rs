//! Fuzzy matching for Ctrl+P and the command palette: the query letters must
//! appear in order; word starts and runs of letters score higher.

#[derive(Debug, Clone, PartialEq)]
pub struct Match {
    pub index: usize,
    pub score: i64,
    /// Char indices of the matched letters, for highlighting.
    pub positions: Vec<usize>,
}

/// Scores one candidate. Spaces in the query are ignored.
pub fn score(query: &str, candidate: &str) -> Option<(i64, Vec<usize>)> {
    let query: Vec<char> = query
        .chars()
        .filter(|c| !c.is_whitespace())
        .flat_map(char::to_lowercase)
        .collect();
    if query.is_empty() {
        return Some((0, Vec::new()));
    }
    let chars: Vec<char> = candidate.chars().collect();
    let lower: Vec<char> = chars
        .iter()
        .map(|c| c.to_lowercase().next().unwrap_or(*c))
        .collect();
    // the file name counts more than the folders before it
    let name_start = chars
        .iter()
        .rposition(|c| *c == '/' || *c == '\\')
        .map_or(0, |i| i + 1);

    let is_word_start = |i: usize| {
        i == 0
            || matches!(chars[i - 1], '/' | '\\' | '_' | '-' | '.' | ' ' | ':')
            || (chars[i].is_uppercase() && chars[i - 1].is_lowercase())
    };

    // left to right; when the previous letter didn't continue a run,
    // jump to a word start if there is one
    // can query[n..] still be found in order starting at `from`?
    let fits = |n: usize, from: usize| {
        let mut rest = query[n..].iter().peekable();
        for c in &lower[from..] {
            if rest.peek() == Some(&c) {
                rest.next();
            }
        }
        rest.peek().is_none()
    };

    let mut positions = Vec::with_capacity(query.len());
    let mut from = 0;
    for (n, &q) in query.iter().enumerate() {
        let rest = &lower[from..];
        let candidates: Vec<usize> = rest
            .iter()
            .enumerate()
            .filter(|(_, c)| **c == q)
            .map(|(i, _)| from + i)
            .collect();
        let first = *candidates.first()?;
        let pick = if positions.last().is_some_and(|&p| p + 1 == first) {
            first
        } else {
            candidates
                .iter()
                .copied()
                .find(|&i| is_word_start(i) && fits(n + 1, i + 1))
                .unwrap_or(first)
        };
        positions.push(pick);
        from = pick + 1;
    }
    let mut score = 0i64;
    for (n, &p) in positions.iter().enumerate() {
        score += 1;
        if is_word_start(p) {
            score += 8;
        }
        if n > 0 && positions[n - 1] + 1 == p {
            score += 5;
        }
        if p >= name_start {
            score += 3;
        }
    }
    // shorter candidates win ties
    score -= chars.len() as i64 / 8;
    Some((score, positions))
}

/// Matches every candidate and returns the best `limit`, best first.
pub fn search<S: AsRef<str>>(query: &str, candidates: &[S], limit: usize) -> Vec<Match> {
    let mut matches: Vec<Match> = candidates
        .iter()
        .enumerate()
        .filter_map(|(index, c)| {
            score(query, c.as_ref()).map(|(score, positions)| Match {
                index,
                score,
                positions,
            })
        })
        .collect();
    matches.sort_by(|a, b| b.score.cmp(&a.score).then(a.index.cmp(&b.index)));
    matches.truncate(limit);
    matches
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn letters_must_be_in_order() {
        assert!(score("abc", "a_b_c").is_some());
        assert!(score("cba", "a_b_c").is_none());
        assert!(score("ABC", "abc").is_some());
        assert_eq!(score("", "anything").unwrap().0, 0);
        // jumping to the word start `_b` would leave no room for `c`
        assert!(score("abc", "axbc_b").is_some());
    }

    #[test]
    fn prefers_word_starts_and_file_names() {
        let files = [
            "src/editor/buffer.rs",
            "crates/reicod-app/src/editor_view.rs",
            "docs/everything.md",
        ];
        let best = search("ev", &files, 3);
        assert_eq!(best[0].index, 1, "{best:?}");
        assert_eq!(best[0].positions, vec![22, 29]); // "editor_view"

        let best = search("buf", &files, 3);
        assert_eq!(best.len(), 1);
        assert_eq!(best[0].index, 0);
    }

    #[test]
    fn spaces_are_ignored() {
        let commands = ["Открыть папку", "Открыть файл", "Сменить тему"];
        let best = search("откр ф", &commands, 3);
        assert_eq!(best[0].index, 1);
    }
}
