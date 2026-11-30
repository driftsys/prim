//! The text of an `.editorconfig` prim is assembling from the file it read and
//! the sections it adds, and where a blank separator line goes in it.

/// The text of a file being assembled, with what [`super::map`] needs to know
/// about its end to decide where a blank separator line goes.
pub(super) struct Layout {
    pub(super) contents: String,
    /// How many lines `contents` already holds.
    line_count: usize,
    /// Whether the last piece pushed ended in a blank line — `true` before
    /// anything is pushed, so nothing separates a file's first piece from
    /// the start of the file.
    is_after_blank_line: bool,
    /// Whether the last piece pushed was a whole section prim added.
    is_after_added_section: bool,
}

impl Layout {
    pub(super) fn new() -> Self {
        Self {
            contents: String::new(),
            line_count: 0,
            is_after_blank_line: true,
            is_after_added_section: false,
        }
    }

    /// Append `piece`: one line of the file prim read, or text prim adds.
    /// Returns the 1-indexed line `piece` starts on.
    pub(super) fn push(&mut self, piece: &str, is_added_section: bool, is_blank: bool) -> usize {
        // The last line of the file prim read may have no line ending; the
        // text after it must start on a line of its own.
        if !self.contents.is_empty() && !self.contents.ends_with('\n') {
            self.contents.push('\n');
            self.line_count += 1;
        }
        let needs_separator = !is_blank
            && !self.is_after_blank_line
            && (is_added_section || self.is_after_added_section);
        if needs_separator {
            self.contents.push('\n');
            self.line_count += 1;
        }
        let first_line = self.line_count + 1;
        self.contents.push_str(piece);
        self.line_count += piece.matches('\n').count();
        self.is_after_blank_line = is_blank;
        self.is_after_added_section = is_added_section;
        first_line
    }
}
