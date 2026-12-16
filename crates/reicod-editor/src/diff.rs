//! Line diff for the git gutter: which lines of the buffer were added or
//! changed since the last commit, and where lines were deleted.
//!
//! Myers' algorithm after trimming the common start and end, which is all a
//! typical edit touches. A diff that would take too long collapses into one
//! "changed" block instead.

use std::ops::Range;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Change {
    Added,
    Modified,
    /// Lines were removed just above `lines.start`; `lines` is empty.
    Deleted,
}

/// A run of lines in the new text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hunk {
    pub lines: Range<usize>,
    pub change: Change,
}

/// Past this many edits the exact diff isn't worth the time.
const MAX_EDITS: usize = 2000;

pub fn line_hunks(old: &str, new: &str) -> Vec<Hunk> {
    let old: Vec<&str> = split(old);
    let new: Vec<&str> = split(new);

    let prefix = old.iter().zip(&new).take_while(|(a, b)| a == b).count();
    let suffix = old[prefix..]
        .iter()
        .rev()
        .zip(new[prefix..].iter().rev())
        .take_while(|(a, b)| a == b)
        .count();
    let a = &old[prefix..old.len() - suffix];
    let b = &new[prefix..new.len() - suffix];

    let ops = match edit_script(a, b) {
        Some(ops) => ops,
        // too different: one block
        None => {
            return block(prefix, a.len(), b.len()).into_iter().collect();
        }
    };

    let mut hunks = Vec::new();
    let (mut deleted, mut inserted_from, mut inserted) = (0, None, 0);
    let mut new_line = prefix;
    let mut flush =
        |deleted: &mut usize, from: &mut Option<usize>, inserted: &mut usize, at: usize| {
            if let Some(hunk) = block(from.unwrap_or(at), *deleted, *inserted) {
                hunks.push(hunk);
            }
            *deleted = 0;
            *inserted = 0;
            *from = None;
        };
    for op in ops {
        match op {
            Op::Equal => {
                flush(&mut deleted, &mut inserted_from, &mut inserted, new_line);
                new_line += 1;
            }
            Op::Delete => deleted += 1,
            Op::Insert => {
                inserted_from.get_or_insert(new_line);
                inserted += 1;
                new_line += 1;
            }
        }
    }
    flush(&mut deleted, &mut inserted_from, &mut inserted, new_line);
    hunks
}

/// `deleted` old lines replaced by `inserted` new ones starting at `at`.
fn block(at: usize, deleted: usize, inserted: usize) -> Option<Hunk> {
    let change = match (deleted, inserted) {
        (0, 0) => return None,
        (0, _) => Change::Added,
        (_, 0) => Change::Deleted,
        _ => Change::Modified,
    };
    Some(Hunk {
        lines: at..at + inserted,
        change,
    })
}

/// Lines without their endings, so CRLF vs LF and a missing last newline don't count.
fn split(text: &str) -> Vec<&str> {
    if text.is_empty() {
        return Vec::new();
    }
    text.split('\n').map(|l| l.trim_end_matches('\r')).collect()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Op {
    Equal,
    Delete,
    Insert,
}

/// The shortest way from `a` to `b`, or `None` past `MAX_EDITS`.
fn edit_script(a: &[&str], b: &[&str]) -> Option<Vec<Op>> {
    let (n, m) = (a.len() as isize, b.len() as isize);
    let max = (n + m) as usize;
    if max == 0 {
        return Some(Vec::new());
    }
    let offset = max as isize + 1;
    let mut v = vec![0isize; 2 * max + 3];
    // v as it was before each round, for k in -d..=d
    let mut trace: Vec<Vec<isize>> = Vec::new();
    let mut found = None;
    'outer: for d in 0..=max.min(MAX_EDITS) as isize {
        trace.push(v[(offset - d) as usize..=(offset + d) as usize].to_vec());
        let mut k = -d;
        while k <= d {
            let i = (offset + k) as usize;
            let mut x = if k == -d || (k != d && v[i - 1] < v[i + 1]) {
                v[i + 1]
            } else {
                v[i - 1] + 1
            };
            let mut y = x - k;
            while x < n && y < m && a[x as usize] == b[y as usize] {
                x += 1;
                y += 1;
            }
            v[i] = x;
            if x >= n && y >= m {
                found = Some(d);
                break 'outer;
            }
            k += 2;
        }
    }
    let total = found?;

    let mut ops = Vec::new();
    let (mut x, mut y) = (n, m);
    for d in (1..=total).rev() {
        let before = &trace[d as usize];
        let at = |k: isize| before[(k + d) as usize];
        let k = x - y;
        let prev_k = if k == -d || (k != d && at(k - 1) < at(k + 1)) {
            k + 1
        } else {
            k - 1
        };
        let prev_x = at(prev_k);
        let prev_y = prev_x - prev_k;
        while x > prev_x && y > prev_y {
            ops.push(Op::Equal);
            x -= 1;
            y -= 1;
        }
        if x == prev_x {
            ops.push(Op::Insert);
        } else {
            ops.push(Op::Delete);
        }
        x = prev_x;
        y = prev_y;
    }
    while x > 0 && y > 0 {
        ops.push(Op::Equal);
        x -= 1;
        y -= 1;
    }
    ops.reverse();
    Some(ops)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn h(lines: Range<usize>, change: Change) -> Hunk {
        Hunk { lines, change }
    }

    #[test]
    fn nothing_changed() {
        assert!(line_hunks("a\nb\n", "a\nb\n").is_empty());
        assert!(line_hunks("a\r\nb", "a\nb").is_empty());
        assert!(line_hunks("", "").is_empty());
    }

    #[test]
    fn added_changed_deleted() {
        assert_eq!(line_hunks("a\nc", "a\nb\nc"), [h(1..2, Change::Added)]);
        assert_eq!(
            line_hunks("a\nb\nc", "a\nB\nc"),
            [h(1..2, Change::Modified)]
        );
        assert_eq!(line_hunks("a\nb\nc", "a\nc"), [h(1..1, Change::Deleted)]);
        assert_eq!(line_hunks("", "x\ny"), [h(0..2, Change::Added)]);
    }

    #[test]
    fn several_hunks() {
        let old = "fn a() {}\nfn b() {}\nfn c() {}\nfn d() {}\nfn e() {}";
        let new = "// top\nfn a() {}\nfn B() {}\nfn c() {}\nfn e() {}\n// end";
        assert_eq!(
            line_hunks(old, new),
            [
                h(0..1, Change::Added),
                h(2..3, Change::Modified),
                h(4..4, Change::Deleted),
                h(5..6, Change::Added),
            ]
        );
    }

    #[test]
    fn moved_lines_are_found() {
        // swapping two lines: one deleted, one added somewhere
        let hunks = line_hunks("x\na\nb\ny", "x\nb\na\ny");
        assert_eq!(hunks.len(), 2);
    }
}
