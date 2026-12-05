//! Just enough EditorConfig to read max_line_length for one file.
//!
//! Files closer to the target override those further up, and a file with
//! `root = true` stops the search. Globs support `*`, `**`, `?` and `{a,b}`;
//! a pattern without `/` matches the file name in any directory.
use std::fs;
use std::path::Path;

/// `Some(Some(n))` for a width, `Some(None)` for `off`, None when unset.
pub(crate) fn max_line_length(file: &Path) -> Option<Option<usize>> {
    let file = fs::canonicalize(file).ok()?;
    let mut configs = Vec::new();
    let mut dir = file.parent();
    while let Some(current) = dir {
        if let Ok(contents) = fs::read_to_string(current.join(".editorconfig")) {
            let root = is_root(&contents);
            configs.push((current.to_path_buf(), contents));
            if root {
                break;
            }
        }
        dir = current.parent();
    }
    let mut result = None;
    for (dir, contents) in configs.iter().rev() {
        let relative = file
            .strip_prefix(dir)
            .ok()?
            .to_string_lossy()
            .replace('\\', "/");
        if let Some(value) = lookup(contents, &relative) {
            result = Some(value);
        }
    }
    result
}

fn is_root(contents: &str) -> bool {
    for line in contents.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            return false;
        }
        if let Some((key, value)) = line.split_once('=') {
            if key.trim().eq_ignore_ascii_case("root") && value.trim().eq_ignore_ascii_case("true")
            {
                return true;
            }
        }
    }
    false
}

fn lookup(contents: &str, relative: &str) -> Option<Option<usize>> {
    let mut active = false;
    let mut result = None;
    for line in contents.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with(['#', ';']) {
            continue;
        }
        if let Some(pattern) = line
            .strip_prefix('[')
            .and_then(|rest| rest.strip_suffix(']'))
        {
            active = section_matches(pattern, relative);
            continue;
        }
        if !active {
            continue;
        }
        if let Some((key, value)) = line.split_once('=') {
            if key.trim().eq_ignore_ascii_case("max_line_length") {
                let value = value.trim();
                if value.eq_ignore_ascii_case("off") {
                    result = Some(None);
                } else if let Ok(width) = value.parse::<usize>() {
                    result = Some(Some(width));
                }
            }
        }
    }
    result
}

fn section_matches(pattern: &str, relative: &str) -> bool {
    let (pattern, target) = if pattern.contains('/') {
        (pattern.trim_start_matches('/').to_owned(), relative)
    } else {
        (
            pattern.to_owned(),
            relative.rsplit('/').next().unwrap_or(relative),
        )
    };
    expand_braces(&pattern)
        .iter()
        .any(|alternative| glob(alternative.as_bytes(), target.as_bytes()))
}

fn expand_braces(pattern: &str) -> Vec<String> {
    let Some(open) = pattern.find('{') else {
        return vec![pattern.to_owned()];
    };
    let Some(close) = pattern[open..].find('}').map(|i| open + i) else {
        return vec![pattern.to_owned()];
    };
    let (head, body, tail) = (
        &pattern[..open],
        &pattern[open + 1..close],
        &pattern[close + 1..],
    );
    body.split(',')
        .flat_map(|choice| expand_braces(&format!("{head}{choice}{tail}")))
        .collect()
}

fn glob(pattern: &[u8], text: &[u8]) -> bool {
    match pattern.first() {
        None => text.is_empty(),
        Some(b'*') if pattern.get(1) == Some(&b'*') => {
            (0..=text.len()).any(|skip| glob(&pattern[2..], &text[skip..]))
        }
        Some(b'*') => (0..=text.len())
            .take_while(|&skip| skip == 0 || text[skip - 1] != b'/')
            .any(|skip| glob(&pattern[1..], &text[skip..])),
        Some(b'?') => !text.is_empty() && text[0] != b'/' && glob(&pattern[1..], &text[1..]),
        Some(&ch) => text.first() == Some(&ch) && glob(&pattern[1..], &text[1..]),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_common_patterns() {
        assert!(section_matches("*", "a/b.md"));
        assert!(section_matches("*.md", "docs/b.md"));
        assert!(section_matches("*.{md,pod}", "x.pod"));
        assert!(!section_matches("*.{md,pod}", "x.rs"));
        assert!(section_matches("docs/**.md", "docs/a/b.md"));
        assert!(!section_matches("docs/*.md", "docs/a/b.md"));
    }

    #[test]
    fn later_sections_win() {
        let config = "root = true\n[*]\nmax_line_length = 72\n[*.md]\nmax_line_length = 80\n";
        assert_eq!(lookup(config, "TODO.md"), Some(Some(80)));
        assert_eq!(lookup(config, "x.pod"), Some(Some(72)));
        assert_eq!(lookup("[*]\nmax_line_length = off\n", "a"), Some(None));
    }
}
