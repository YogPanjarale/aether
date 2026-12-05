//! Diagnostics for the Aether compiler.
//!
//! A [`Diagnostic`] is plain data: a severity, an optional code, a message,
//! an optional primary location, labels and notes. [`Diagnostic::render`]
//! turns it into the text the compiler prints, in a format close to rustc's:
//!
//! ```text
//! error[E0001]: checking is not implemented yet
//!  --> tests/ui/check/not-implemented.ae:3:1
//!   |
//! 3 | system Demo {}
//!   | ^^^^^^ the checker stops here
//!   |
//!   = note: sitting 1 only accepts files without code
//! ```
//!
//! The UI tests compare this text exactly, so changes to the format show up
//! as test diffs.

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

/// A position in a source file. Lines and columns count from 1; columns
/// count characters, not bytes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Location {
    pub file: String,
    pub line: u32,
    pub column: u32,
}

/// Text attached to part of the primary line: `^^^^ text`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Label {
    /// First column underlined, counted from 1.
    pub column: u32,
    /// Number of characters underlined (at least 1 is drawn).
    pub width: u32,
    pub text: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Diagnostic {
    pub severity: Severity,
    pub code: Option<&'static str>,
    pub message: String,
    pub location: Option<Location>,
    pub labels: Vec<Label>,
    pub notes: Vec<String>,
}

impl Diagnostic {
    pub fn error(message: impl Into<String>) -> Self {
        Self {
            severity: Severity::Error,
            code: None,
            message: message.into(),
            location: None,
            labels: Vec::new(),
            notes: Vec::new(),
        }
    }

    pub fn with_code(mut self, code: &'static str) -> Self {
        self.code = Some(code);
        self
    }

    pub fn at(mut self, file: impl Into<String>, line: u32, column: u32) -> Self {
        self.location = Some(Location {
            file: file.into(),
            line,
            column,
        });
        self
    }

    pub fn with_label(mut self, column: u32, width: u32, text: impl Into<String>) -> Self {
        self.labels.push(Label {
            column,
            width,
            text: text.into(),
        });
        self
    }

    pub fn with_note(mut self, note: impl Into<String>) -> Self {
        self.notes.push(note.into());
        self
    }

    /// Renders the diagnostic. `source` is the text of the file named in
    /// the location; without it, no source line is shown.
    pub fn render(&self, source: Option<&str>) -> String {
        let mut out = String::new();
        out.push_str(self.severity.as_str());
        if let Some(code) = self.code {
            let _ = write!(out, "[{code}]");
        }
        let _ = writeln!(out, ": {}", self.message);

        let line_text = match (&self.location, source) {
            (Some(loc), Some(src)) => src.lines().nth(loc.line.saturating_sub(1) as usize),
            _ => None,
        };
        // Width of the line-number gutter.
        let gutter = self.location.as_ref().map_or(1, |loc| loc.line.to_string().len());
        let pad = " ".repeat(gutter);

        if let Some(loc) = &self.location {
            let _ = writeln!(out, "{pad}--> {}:{}:{}", loc.file, loc.line, loc.column);
            if let Some(text) = line_text {
                let _ = writeln!(out, "{pad} |");
                let _ = writeln!(out, "{} | {}", loc.line, text.trim_end());
                for label in &self.labels {
                    let indent = " ".repeat(label.column.saturating_sub(1) as usize);
                    let marks = "^".repeat(label.width.max(1) as usize);
                    let sep = if label.text.is_empty() { "" } else { " " };
                    let _ = writeln!(out, "{pad} | {indent}{marks}{sep}{}", label.text);
                }
            }
        }
        if !self.notes.is_empty() {
            let _ = writeln!(out, "{pad} |");
            for note in &self.notes {
                let _ = writeln!(out, "{pad} = note: {note}");
            }
        }
        out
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
    fn full() {
        let src = "// comment\n\nsystem Demo {}\n";
        let d = Diagnostic::error("checking is not implemented yet")
            .with_code("E0001")
            .at("demo.ae", 3, 1)
            .with_label(1, 6, "the checker stops here")
            .with_note("sitting 1 only accepts files without code");
        assert_eq!(
            d.render(Some(src)),
            "error[E0001]: checking is not implemented yet\n \
             --> demo.ae:3:1\n  \
             |\n\
             3 | system Demo {}\n  \
             | ^^^^^^ the checker stops here\n  \
             |\n  \
             = note: sitting 1 only accepts files without code\n"
        );
    }

    #[test]
    fn wide_gutter() {
        let src = "\n".repeat(11) + "x";
        let d = Diagnostic::error("m").at("f.ae", 12, 1).with_label(1, 1, "");
        assert_eq!(
            d.render(Some(&src)),
            "error: m\n  --> f.ae:12:1\n   |\n12 | x\n   | ^\n"
        );
    }
}
