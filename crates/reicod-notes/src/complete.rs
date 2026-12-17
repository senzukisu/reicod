//! Suggestions while typing a `[[link`: what has been typed so far, and which
//! note names fit it best.

/// If the cursor is inside an unclosed `[[`, the byte offset where the name
/// starts (right after `[[`) and the name typed so far.
pub fn link_query(before_cursor: &str) -> Option<(usize, &str)> {
    let open = before_cursor.rfind("[[")?;
    let query = &before_cursor[open + 2..];
    // already closed, or past the name into a heading or a label
    if query.contains("]]") || query.contains(['|', '#', '[', ']']) {
        return None;
    }
    Some((open + 2, query))
}

/// Inside `[[file.rs#sym`: the byte offset where the symbol starts, the file
/// part and the symbol typed so far. Only for code links.
pub fn symbol_query(before_cursor: &str) -> Option<(usize, &str, &str)> {
    let open = before_cursor.rfind("[[")?;
    let inner = &before_cursor[open + 2..];
    if inner.contains("]]") || inner.contains(['|', '[', ']']) {
        return None;
    }
    let (file, symbol) = inner.split_once('#')?;
    crate::code::code_link(file)?;
    Some((before_cursor.len() - symbol.len(), file, symbol))
}

/// Best matches first, at most `limit`: names that start with the query, then
/// a word inside that starts with it, then ones that merely contain it, then
/// ones with the letters in order. Case doesn't matter; ties go to the shorter.
pub fn rank<'a>(
    query: &str,
    names: impl IntoIterator<Item = &'a str>,
    limit: usize,
) -> Vec<&'a str> {
    let query = query.trim().to_lowercase();
    let mut scored: Vec<(u8, usize, &str)> = names
        .into_iter()
        .filter_map(|name| {
            let lower = name.to_lowercase();
            let score = if query.is_empty() || lower.starts_with(&query) {
                0
            } else if lower
                .split(|c: char| !c.is_alphanumeric())
                .any(|word| word.starts_with(&query))
            {
                1
            } else if lower.contains(&query) {
                2
            } else if in_order(&query, &lower) {
                3
            } else {
                return None;
            };
            Some((score, name.chars().count(), name))
        })
        .collect();
    scored.sort_by(|a, b| (a.0, a.1, a.2).cmp(&(b.0, b.1, b.2)));
    scored.dedup_by(|a, b| a.2.eq_ignore_ascii_case(b.2));
    scored
        .into_iter()
        .take(limit)
        .map(|(_, _, name)| name)
        .collect()
}

fn in_order(query: &str, name: &str) -> bool {
    let mut chars = name.chars();
    query.chars().all(|q| chars.any(|c| c == q))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn symbol_queries() {
        assert_eq!(
            symbol_query("see [[src/a.rs#ru"),
            Some((15, "src/a.rs", "ru"))
        );
        assert_eq!(symbol_query("see [[src/a.rs#"), Some((15, "src/a.rs", "")));
        assert_eq!(symbol_query("see [[Note#He"), None);
        assert_eq!(symbol_query("[[a.rs#x]] done"), None);
    }

    #[test]
    fn finds_the_open_link() {
        assert_eq!(link_query("see [[Ru"), Some((6, "Ru")));
        assert_eq!(link_query("see [["), Some((6, "")));
        assert_eq!(link_query("[[a]] and [[b"), Some((12, "b")));
        assert_eq!(link_query("see [[done]] now"), None);
        assert_eq!(link_query("[[Note#Head"), None);
        assert_eq!(link_query("[[Note|lab"), None);
        assert_eq!(link_query("no link"), None);
        assert_eq!(
            link_query("заметка [[Пла"),
            Some(("заметка [[".len(), "Пла"))
        );
    }

    #[test]
    fn ranks_names() {
        let names = [
            "Rust notes",
            "Trust",
            "Roadmap",
            "Ideas for rust",
            "Groceries",
        ];
        assert_eq!(
            rank("ru", names, 10),
            ["Rust notes", "Ideas for rust", "Trust"]
        );
        assert_eq!(rank("rdmp", names, 10), ["Roadmap"]);
        assert_eq!(rank("", names, 2), ["Trust", "Roadmap"]);
        assert_eq!(
            rank("план", ["План", "Планы на год", "Отпуск"], 10),
            ["План", "Планы на год"]
        );
    }
}
