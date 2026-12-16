//! `Editing {file}[ on {branch}]`: `{name}` is replaced by a variable, and a
//! `[…]` part disappears when a variable inside it is empty. `{{`, `}}`, `[[`
//! and `]]` stand for the characters themselves.

use std::collections::HashMap;

/// Variables a template can use, with what they mean (for the settings page).
pub const VARIABLES: &[(&str, &str, &str)] = &[
    ("file", "имя файла", "file name"),
    ("path", "путь в проекте", "path in the project"),
    ("extension", "расширение", "extension"),
    ("language", "язык", "language"),
    ("project", "папка проекта", "project folder"),
    ("branch", "ветка git", "git branch"),
    ("line", "строка курсора", "cursor line"),
    ("column", "столбец курсора", "cursor column"),
    ("lines", "строк в файле", "lines in the file"),
    ("problems", "ошибок в файле", "problems in the file"),
    ("app", "ReiCod", "ReiCod"),
    ("version", "версия ReiCod", "ReiCod version"),
];

pub type Vars = HashMap<&'static str, String>;

/// Fills `template` in. Unknown names are kept as written, so a typo shows.
pub fn render(template: &str, vars: &Vars) -> String {
    let mut out = String::new();
    // the optional part being built, and whether a variable in it was empty
    let mut optional: Option<(String, bool)> = None;
    let push = |out: &mut String, optional: &mut Option<(String, bool)>, text: &str| match optional
    {
        Some((part, _)) => part.push_str(text),
        None => out.push_str(text),
    };
    let mut chars = template.chars().peekable();
    while let Some(c) = chars.next() {
        let doubled = matches!(c, '{' | '}' | '[' | ']') && chars.peek() == Some(&c);
        if doubled {
            chars.next();
            push(&mut out, &mut optional, &c.to_string());
            continue;
        }
        match c {
            '[' if optional.is_none() => optional = Some((String::new(), false)),
            ']' if optional.is_some() => {
                let (part, missing) = optional.take().unwrap();
                if !missing {
                    out.push_str(&part);
                }
            }
            '{' => {
                let mut name = String::new();
                let mut closed = false;
                for c in chars.by_ref() {
                    if c == '}' {
                        closed = true;
                        break;
                    }
                    name.push(c);
                }
                match (closed, vars.get(name.trim())) {
                    (true, Some(value)) => {
                        if value.is_empty() {
                            if let Some((_, missing)) = &mut optional {
                                *missing = true;
                            }
                        }
                        push(&mut out, &mut optional, value);
                    }
                    _ => {
                        let raw = if closed {
                            format!("{{{name}}}")
                        } else {
                            format!("{{{name}")
                        };
                        push(&mut out, &mut optional, &raw);
                    }
                }
            }
            c => push(&mut out, &mut optional, &c.to_string()),
        }
    }
    // an unclosed `[`: keep what's there
    if let Some((part, missing)) = optional {
        if !missing {
            out.push('[');
            out.push_str(&part);
        }
    }
    out.trim().to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn vars() -> Vars {
        Vars::from([
            ("file", "main.rs".to_owned()),
            ("project", "reicod".to_owned()),
            ("branch", String::new()),
            ("line", "12".to_owned()),
        ])
    }

    #[test]
    fn fills_variables() {
        assert_eq!(render("Editing {file}", &vars()), "Editing main.rs");
        assert_eq!(render("{ file }:{line}", &vars()), "main.rs:12");
        assert_eq!(render("  {project}  ", &vars()), "reicod");
        assert_eq!(render("{nope} and {file", &vars()), "{nope} and {file");
        assert_eq!(render("{{file}} [[x]]", &vars()), "{file} [x]");
    }

    #[test]
    fn drops_empty_optional_parts() {
        assert_eq!(render("{project}[ · {branch}]", &vars()), "reicod");
        assert_eq!(
            render("{project}[ · line {line}]", &vars()),
            "reicod · line 12"
        );
        assert_eq!(render("[on {branch}]", &vars()), "");
        assert_eq!(render("a [b", &vars()), "a [b");
        assert_eq!(
            render("Проект {project}[, ветка {branch}]", &vars()),
            "Проект reicod"
        );
    }
}
