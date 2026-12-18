//! The VS Code snippets (`editors/vscode/snippets/aether.json`) must be
//! Aether: each, with its placeholders filled by their defaults, parses at
//! the top of a file, in a function's body or in a system.

use aether_syntax::{SourceFile, lex, parse_file};

fn snippets() -> String {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../editors/vscode/snippets/aether.json"
    );
    std::fs::read_to_string(path).expect("snippets file")
}

/// The JSON string starting at `text[0]` (a `"`), unescaped, and the rest.
fn string(text: &str) -> (String, &str) {
    let mut out = String::new();
    let mut chars = text[1..].char_indices();
    while let Some((i, c)) = chars.next() {
        match c {
            '"' => return (out, &text[i + 2..]),
            '\\' => match chars.next().map(|(_, c)| c) {
                Some('n') => out.push('\n'),
                Some('t') => out.push('\t'),
                Some(c) => out.push(c),
                None => break,
            },
            c => out.push(c),
        }
    }
    panic!("an unterminated string in the snippets");
}

/// Each snippet's name and body, its lines joined.
fn bodies(text: &str) -> Vec<(String, String)> {
    let mut found = Vec::new();
    let mut rest = text;
    while let Some(at) = rest.find("\"prefix\"") {
        // The snippet's name is the last string key before `{`.
        let head = &rest[..at];
        let open = head.rfind('{').expect("a snippet object");
        let key_end = head[..open].rfind('"').expect("a name");
        let key_start = head[..key_end].rfind('"').expect("a name");
        let name = head[key_start + 1..key_end].to_string();
        let body_at = rest[at..].find("\"body\": [").expect("a body") + at + "\"body\": [".len();
        let mut tail = &rest[body_at..];
        let mut lines = Vec::new();
        loop {
            tail = tail.trim_start_matches([' ', '\n', ',']);
            if tail.starts_with(']') {
                break;
            }
            let (s, after) = string(tail);
            lines.push(s);
            tail = after;
        }
        found.push((name, lines.join("\n")));
        rest = tail;
    }
    found
}

/// The snippet as typed with each placeholder's default: `${1:x}` is `x`,
/// `${1|a,b|}` is `a`, `$1` repeats what `${1:...}` was, and `$0` and
/// `${2}` are empty.
fn expand(body: &str) -> String {
    let mut values: Vec<(String, String)> = Vec::new();
    let mut out = String::new();
    let mut rest = body;
    while let Some(i) = rest.find('$') {
        out.push_str(&rest[..i]);
        rest = &rest[i + 1..];
        if let Some(inner) = rest.strip_prefix('{') {
            let end = inner.find('}').expect("a closed placeholder");
            let p = &inner[..end];
            let (n, value) = if let Some((n, d)) = p.split_once(':') {
                (n, d.to_string())
            } else if let Some((n, choices)) = p.split_once('|') {
                (
                    n,
                    choices
                        .trim_end_matches('|')
                        .split(',')
                        .next()
                        .unwrap_or("")
                        .to_string(),
                )
            } else {
                (p, String::new())
            };
            values.push((n.to_string(), value.clone()));
            out.push_str(&value);
            rest = &inner[end + 1..];
        } else {
            let digits = rest.chars().take_while(char::is_ascii_digit).count();
            let n = &rest[..digits];
            if let Some((_, v)) = values.iter().find(|(k, _)| k == n) {
                out.push_str(v);
            }
            rest = &rest[digits..];
        }
    }
    out.push_str(rest);
    out.replace('\t', "    ")
}

fn parses(src: &str) -> bool {
    let file = SourceFile::new("snippet.ae", src.to_string());
    let (tokens, lex_errors) = lex(&file);
    let (_, errors) = parse_file(&file, &tokens);
    lex_errors.is_empty() && errors.is_empty()
}

#[test]
fn every_snippet_parses() {
    let all = bodies(&snippets());
    assert!(all.len() >= 20, "only {} snippets found", all.len());
    for (name, body) in all {
        let code = expand(&body);
        let places = [
            code.clone(),
            format!("fn f() {{\n{code}\n}}"),
            format!("system S {{\n{code}\n}}"),
        ];
        assert!(
            places.iter().any(|p| parses(p)),
            "snippet `{name}` doesn't parse anywhere:\n{code}"
        );
    }
}
