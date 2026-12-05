//! Source files and spans.

use aether_diag::Diagnostic;

/// A byte range `lo..hi` in one source file.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub struct Span {
    pub lo: u32,
    pub hi: u32,
}

impl Span {
    pub fn new(lo: usize, hi: usize) -> Self {
        Span {
            lo: lo as u32,
            hi: hi as u32,
        }
    }

    /// The smallest span covering both.
    pub fn to(self, other: Span) -> Span {
        Span {
            lo: self.lo.min(other.lo),
            hi: self.hi.max(other.hi),
        }
    }

    pub fn len(self) -> usize {
        (self.hi - self.lo) as usize
    }

    pub fn is_empty(self) -> bool {
        self.hi == self.lo
    }
}

/// A file's text, with a line index for turning spans into positions.
pub struct SourceFile {
    /// The path as diagnostics print it (SPEC.md 12.1).
    pub name: String,
    pub text: String,
    /// Byte offset of the start of each line.
    line_starts: Vec<usize>,
}

impl SourceFile {
    pub fn new(name: impl Into<String>, text: impl Into<String>) -> Self {
        let text = text.into();
        let mut line_starts = vec![0];
        line_starts.extend(text.match_indices('\n').map(|(i, _)| i + 1));
        SourceFile {
            name: name.into(),
            text,
            line_starts,
        }
    }

    /// 1-based line and character column of a byte offset.
    pub fn line_col(&self, offset: u32) -> (u32, u32) {
        let offset = (offset as usize).min(self.text.len());
        let line = self.line_starts.partition_point(|&s| s <= offset) - 1;
        let start = self.line_starts[line];
        let column = self.text[start..offset].chars().count() + 1;
        (line as u32 + 1, column as u32)
    }

    /// Line, column and width in characters of a span, for a label. A span
    /// that runs past the end of its first line is cut at the line's end.
    pub fn label_pos(&self, span: Span) -> (u32, u32, u32) {
        let (line, column) = self.line_col(span.lo);
        let start = span.lo as usize;
        let line_end = self.text[start..]
            .find(['\n', '\r'])
            .map_or(self.text.len(), |i| start + i);
        let end = (span.hi as usize).min(line_end).max(start);
        let width = self.text[start..end].chars().count().max(1);
        (line, column, width as u32)
    }

    /// Adds a primary label for `span` to a diagnostic about this file.
    pub fn primary(&self, diag: Diagnostic, span: Span, text: impl Into<String>) -> Diagnostic {
        let (line, column, width) = self.label_pos(span);
        diag.in_file(self.name.clone()).primary(line, column, width, text)
    }

    /// Adds a secondary label for `span` to a diagnostic about this file.
    pub fn secondary(&self, diag: Diagnostic, span: Span, text: impl Into<String>) -> Diagnostic {
        let (line, column, width) = self.label_pos(span);
        diag.in_file(self.name.clone())
            .secondary(line, column, width, text)
    }

    pub fn slice(&self, span: Span) -> &str {
        &self.text[span.lo as usize..span.hi as usize]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn line_and_column() {
        let f = SourceFile::new("f.ae", "ab\n°c d\n\nx");
        assert_eq!(f.line_col(0), (1, 1));
        assert_eq!(f.line_col(2), (1, 3));
        assert_eq!(f.line_col(3), (2, 1));
        // `°` is two bytes but one column.
        assert_eq!(f.line_col(6), (2, 3));
        assert_eq!(f.line_col(10), (4, 1));
    }

    #[test]
    fn labels_stop_at_the_end_of_the_line() {
        let f = SourceFile::new("f.ae", "\"abc\r\nnext");
        assert_eq!(f.label_pos(Span::new(0, 10)), (1, 1, 4));
        assert_eq!(f.label_pos(Span::new(6, 6)), (2, 1, 1));
    }
}
