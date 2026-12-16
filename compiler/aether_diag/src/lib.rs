//! Diagnostics for the Aether compiler.
//!
//! A [`Diagnostic`] is plain data: a severity, an optional code, a message,
//! labels on source lines, notes and help. [`Diagnostic::render`] turns it
//! into the text the compiler prints, in the format fixed by `SPEC.md`
//! section 12.1:
//!
//! ```text
//! error[E0702]: peripheral `board.pins.pa5` is already owned
//!   --> src/main.ae:21:20
//!    |
//! 12 |         owns led = board.pins.pa5.into_output()
//!    |                    -------------- first taken by task `heartbeat`
//! ...
//! 21 |         owns led = board.pins.pa5.into_output()
//!    |                    ^^^^^^^^^^^^^^ taken again by task `blink_fast`
//!    |
//! help: give the pin to one task, and send that task commands through a channel
//! ```
//!
//! The UI tests compare this text exactly, so any change to the format shows
//! up as a test diff.

use std::fmt::Write as _;

/// How serious a diagnostic is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Severity {
    Error,
    Warning,
}

impl Severity {
    fn as_str(self) -> &'static str {
        match self {
            Severity::Error => "error",
            Severity::Warning => "warning",
        }
    }
}

/// Marks part of one source line. Lines and columns count from 1; columns
/// count characters, not bytes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Label {
    pub line: u32,
    pub column: u32,
    /// Characters underlined; at least one mark is drawn.
    pub width: u32,
    pub text: String,
    /// Primary labels are drawn with `^` and give the `-->` location;
    /// secondary labels are drawn with `-`.
    pub primary: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Diagnostic {
    pub severity: Severity,
    pub code: Option<&'static str>,
    pub message: String,
    /// The file the labels refer to.
    pub file: Option<String>,
    pub labels: Vec<Label>,
    pub notes: Vec<String>,
    pub help: Vec<String>,
}

impl Diagnostic {
    pub fn error(message: impl Into<String>) -> Self {
        Self::new(Severity::Error, message.into())
    }

    pub fn warning(message: impl Into<String>) -> Self {
        Self::new(Severity::Warning, message.into())
    }

    fn new(severity: Severity, message: String) -> Self {
        Self {
            severity,
            code: None,
            message,
            file: None,
            labels: Vec::new(),
            notes: Vec::new(),
            help: Vec::new(),
        }
    }

    pub fn with_code(mut self, code: &'static str) -> Self {
        self.code = Some(code);
        self
    }

    pub fn in_file(mut self, file: impl Into<String>) -> Self {
        self.file = Some(file.into());
        self
    }

    pub fn primary(self, line: u32, column: u32, width: u32, text: impl Into<String>) -> Self {
        self.label(line, column, width, text.into(), true)
    }

    pub fn secondary(self, line: u32, column: u32, width: u32, text: impl Into<String>) -> Self {
        self.label(line, column, width, text.into(), false)
    }

    fn label(mut self, line: u32, column: u32, width: u32, text: String, primary: bool) -> Self {
        self.labels.push(Label {
            line,
            column,
            width,
            text,
            primary,
        });
        self
    }

    /// A fact the compiler used. Multi-line text is indented to line up.
    pub fn note(mut self, text: impl Into<String>) -> Self {
        self.notes.push(text.into());
        self
    }

    /// A suggested change. Multi-line text is indented to line up.
    pub fn help(mut self, text: impl Into<String>) -> Self {
        self.help.push(text.into());
        self
    }

    /// The label that gives the `-->` location: the first primary label, or
    /// failing that the first label.
    pub fn main_label(&self) -> Option<&Label> {
        self.labels.iter().find(|l| l.primary).or(self.labels.first())
    }

    /// Renders the diagnostic. `source` is the text of `file`; without it no
    /// source lines are shown.
    pub fn render(&self, source: Option<&str>) -> String {
        let mut out = String::new();
        out.push_str(self.severity.as_str());
        if let Some(code) = self.code {
            let _ = write!(out, "[{code}]");
        }
        let _ = writeln!(out, ": {}", self.message);

        let rows = self.snippet_rows();
        let pad = rows
            .iter()
            .filter_map(|r| match r {
                Row::Line(n) => Some(digits(*n)),
                Row::Gap => None,
            })
            .max()
            .unwrap_or(1);
        let gutter = " ".repeat(pad);

        if let (Some(file), Some(main)) = (&self.file, self.main_label()) {
            let _ = writeln!(out, "{gutter}--> {file}:{}:{}", main.line, main.column);
        }

        let source_lines: Option<Vec<&str>> = source.map(|s| s.lines().collect());
        let mut drew_snippet = false;
        if let Some(lines) = &source_lines
            && !rows.is_empty()
        {
            drew_snippet = true;
            let _ = writeln!(out, "{gutter} |");
            for row in &rows {
                let Row::Line(n) = *row else {
                    out.push_str("...\n");
                    continue;
                };
                let text = lines.get(n as usize - 1).copied().unwrap_or("").trim_end();
                if text.is_empty() {
                    let _ = writeln!(out, "{n:>pad$} |");
                } else {
                    let _ = writeln!(out, "{n:>pad$} | {text}");
                }
                let mut on_line: Vec<&Label> = self.labels.iter().filter(|l| l.line == n).collect();
                on_line.sort_by_key(|l| l.column);
                for label in on_line {
                    let indent = " ".repeat(label.column.saturating_sub(1) as usize);
                    let mark = if label.primary { "^" } else { "-" };
                    let marks = mark.repeat(label.width.max(1) as usize);
                    let _ = write!(out, "{gutter} | {indent}{marks}");
                    if !label.text.is_empty() {
                        let _ = write!(out, " {}", label.text);
                    }
                    out.push('\n');
                }
            }
        }

        if !self.notes.is_empty() || !self.help.is_empty() {
            if drew_snippet {
                let _ = writeln!(out, "{gutter} |");
            }
            for note in &self.notes {
                push_indented(&mut out, "note: ", note);
            }
            for help in &self.help {
                push_indented(&mut out, "help: ", help);
            }
        }
        out
    }

    /// Which source lines to show, with gaps, per SPEC.md 12.1: lines two
    /// apart show the line between them; further apart get a `...` row.
    fn snippet_rows(&self) -> Vec<Row> {
        let mut lines: Vec<u32> = self.labels.iter().map(|l| l.line).collect();
        lines.sort_unstable();
        lines.dedup();
        let mut rows = Vec::new();
        for (i, &n) in lines.iter().enumerate() {
            if i > 0 {
                let prev = lines[i - 1];
                if n == prev + 2 {
                    rows.push(Row::Line(prev + 1));
                } else if n > prev + 2 {
                    rows.push(Row::Gap);
                }
            }
            rows.push(Row::Line(n));
        }
        rows
    }
}

/// Renders several diagnostics for one file, separated by blank lines.
impl Diagnostic {
    /// The diagnostic as one line of JSON, for editors (`aether check
    /// --message-format json`, SPEC 12.1). Labels keep their 1-based lines
    /// and character columns.
    pub fn to_json(&self) -> String {
        let mut out = String::from("{");
        let _ = write!(out, "\"severity\":{}", json_str(self.severity.as_str()));
        match self.code {
            Some(code) => {
                let _ = write!(out, ",\"code\":{}", json_str(code));
            }
            None => out.push_str(",\"code\":null"),
        }
        let _ = write!(out, ",\"message\":{}", json_str(&self.message));
        match &self.file {
            Some(file) => {
                let _ = write!(out, ",\"file\":{}", json_str(file));
            }
            None => out.push_str(",\"file\":null"),
        }
        out.push_str(",\"labels\":[");
        for (i, l) in self.labels.iter().enumerate() {
            if i > 0 {
                out.push(',');
            }
            let _ = write!(
                out,
                "{{\"line\":{},\"column\":{},\"width\":{},\"text\":{},\"primary\":{}}}",
                l.line,
                l.column,
                l.width,
                json_str(&l.text),
                l.primary
            );
        }
        out.push(']');
        for (key, list) in [("notes", &self.notes), ("help", &self.help)] {
            let items: Vec<String> = list.iter().map(|t| json_str(t)).collect();
            let _ = write!(out, ",\"{key}\":[{}]", items.join(","));
        }
        out.push('}');
        out
    }
}

/// A JSON string literal.
/// `s` as a JSON string, with its quotes.
pub fn json_str(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                let _ = write!(out, "\\u{:04x}", c as u32);
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

pub fn render_all(diagnostics: &[Diagnostic], source: Option<&str>) -> String {
    diagnostics
        .iter()
        .map(|d| d.render(source))
        .collect::<Vec<_>>()
        .join("\n")
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Row {
    Line(u32),
    Gap,
}

fn digits(n: u32) -> usize {
    n.to_string().len()
}

fn push_indented(out: &mut String, prefix: &str, text: &str) {
    for (i, line) in text.lines().enumerate() {
        if i == 0 {
            out.push_str(prefix);
        } else {
            out.push_str(&" ".repeat(prefix.len()));
        }
        out.push_str(line.trim_end());
        out.push('\n');
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn message_only() {
        let d = Diagnostic::error("cannot read `x.ae`");
        assert_eq!(d.render(None), "error: cannot read `x.ae`\n");
    }

    #[test]
    fn message_with_note_and_no_snippet() {
        let d = Diagnostic::error("unknown command `x`").note("run `aether --help` for usage");
        assert_eq!(
            d.render(None),
            "error: unknown command `x`\nnote: run `aether --help` for usage\n"
        );
    }

    #[test]
    fn primary_and_secondary_with_gap() {
        let mut src = String::new();
        for i in 1..=21 {
            if i == 12 || i == 21 {
                src.push_str("        owns led = board.pins.pa5.into_output()\n");
            } else {
                src.push_str(&format!("// line {i}\n"));
            }
        }
        let d = Diagnostic::error("peripheral `board.pins.pa5` is already owned")
            .with_code("E0702")
            .in_file("src/main.ae")
            .secondary(12, 20, 14, "first taken by task `heartbeat`")
            .primary(21, 20, 14, "taken again by task `blink_fast`")
            .help("give the pin to one task, and send that task commands through a channel");
        let expected = "\
error[E0702]: peripheral `board.pins.pa5` is already owned
  --> src/main.ae:21:20
   |
12 |         owns led = board.pins.pa5.into_output()
   |                    -------------- first taken by task `heartbeat`
...
21 |         owns led = board.pins.pa5.into_output()
   |                    ^^^^^^^^^^^^^^ taken again by task `blink_fast`
   |
help: give the pin to one task, and send that task commands through a channel
";
        assert_eq!(d.render(Some(&src)), expected);
    }

    #[test]
    fn lines_two_apart_show_the_middle_line() {
        let src = "a\nb\nc\n";
        let d = Diagnostic::error("m")
            .in_file("f.ae")
            .secondary(1, 1, 1, "x")
            .primary(3, 1, 1, "y");
        assert_eq!(
            d.render(Some(src)),
            "error: m\n --> f.ae:3:1\n  |\n1 | a\n  | - x\n2 | b\n3 | c\n  | ^ y\n"
        );
    }

    #[test]
    fn labels_on_one_line_in_column_order() {
        let src = "let bad = v + i\n";
        let d = Diagnostic::error("cannot add `Volt` and `Ampere`")
            .with_code("E0203")
            .in_file("p.ae")
            .secondary(1, 15, 1, "`Ampere`")
            .primary(1, 13, 1, "")
            .secondary(1, 11, 1, "`Volt`");
        assert_eq!(
            d.render(Some(src)),
            "error[E0203]: cannot add `Volt` and `Ampere`\n --> p.ae:1:13\n  |\n1 | let bad = v + i\n  |           - `Volt`\n  |             ^\n  |               - `Ampere`\n"
        );
    }

    #[test]
    fn multi_line_notes_and_help_are_indented() {
        let src = "x\n";
        let d = Diagnostic::error("m")
            .in_file("f.ae")
            .primary(1, 1, 1, "")
            .note("worst-case response time is 8 ms:\n  own execution  4 ms")
            .help("first line\nsecond line");
        assert_eq!(
            d.render(Some(src)),
            "error: m\n --> f.ae:1:1\n  |\n1 | x\n  | ^\n  |\nnote: worst-case response time is 8 ms:\n        own execution  4 ms\nhelp: first line\n      second line\n"
        );
    }

    #[test]
    fn several_diagnostics_are_separated_by_a_blank_line() {
        let a = Diagnostic::error("a");
        let b = Diagnostic::warning("b").with_code("W0605");
        assert_eq!(render_all(&[a, b], None), "error: a\n\nwarning[W0605]: b\n");
    }
}
