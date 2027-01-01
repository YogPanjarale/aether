//! The VS Code grammar (`editors/vscode`) must agree with the lexer: the
//! same reserved keywords and the same unit symbols.

use std::collections::BTreeSet;

use aether_syntax::Keyword;
use aether_syntax::units::UNITS;

fn grammar() -> String {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../editors/vscode/syntaxes/aether.tmLanguage.json"
    );
    std::fs::read_to_string(path).expect("grammar file")
}

/// The JSON object that follows `"key": {`, found by brace counting.
fn section<'a>(text: &'a str, key: &str) -> &'a str {
    let start = text
        .find(&format!("\"{key}\": {{"))
        .unwrap_or_else(|| panic!("no `{key}` in the grammar"));
    let open = start + text[start..].find('{').expect("brace");
    let mut depth = 0;
    for (i, c) in text[open..].char_indices() {
        match c {
            '{' => depth += 1,
            '}' => {
                depth -= 1;
                if depth == 0 {
                    return &text[open..=open + i];
                }
            }
            _ => {}
        }
    }
    panic!("unbalanced `{key}`");
}

#[test]
fn keywords_match_the_lexer() {
    let text = grammar();
    let keywords = section(&text, "keywords");
    // Every keyword pattern is written `\\b(?:a|b|c)\\b` in the JSON.
    let mut found = BTreeSet::new();
    for group in keywords.split("(?:").skip(1) {
        let words = group.split(')').next().expect("group");
        found.extend(words.split('|').map(str::to_string));
    }
    let expected: BTreeSet<String> = Keyword::ALL.iter().map(|k| k.as_str().to_string()).collect();
    assert_eq!(found, expected, "grammar keywords differ from `Keyword::ALL`");
}

#[test]
fn units_match_the_lexer() {
    let text = grammar();
    let numbers = section(&text, "numbers");
    let marker = "[ \\\\t]*(";
    let at = numbers.find(marker).expect("quantity pattern") + marker.len();
    let list = &numbers[at..at + numbers[at..].find(')').expect("unit group")];
    // `*` and `^` are escaped in the pattern, as `\\*` in the JSON.
    let found: BTreeSet<String> = list.split('|').map(|s| s.replace("\\\\", "")).collect();
    let expected: BTreeSet<String> = UNITS.iter().map(|u| u.symbol.to_string()).collect();
    assert_eq!(found, expected, "grammar units differ from `UNITS`");
    // Longer symbols must come before their prefixes (`ms` before `m`,
    // `km/s` before `km`), or the shorter one would match first.
    let order: Vec<String> = list.split('|').map(|s| s.replace("\\\\", "")).collect();
    for (i, a) in order.iter().enumerate() {
        for b in &order[..i] {
            assert!(!a.starts_with(b.as_str()), "`{a}` comes after its prefix `{b}`");
        }
    }
}
