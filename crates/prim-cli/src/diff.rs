//! Unified-diff rendering for `--diff` (FR-5.3).

use std::path::Path;

use similar::TextDiff;

use crate::machine_path;

/// Render a unified diff of `original` → `formatted` for `path`, with the
/// conventional `a/<path>` and `b/<path>` headers. On Unix, the headers carry
/// the original path bytes. Returns no bytes when the inputs are identical.
pub fn unified(path: &Path, original: &str, formatted: &str) -> Vec<u8> {
    if original == formatted {
        return Vec::new();
    }

    let mut out = b"--- a/".to_vec();
    machine_path::append_bytes(&mut out, path);
    out.extend_from_slice(b"\n+++ b/");
    machine_path::append_bytes(&mut out, path);
    out.push(b'\n');

    TextDiff::from_lines(original, formatted)
        .unified_diff()
        .to_writer(&mut out)
        .expect("writing to a byte buffer cannot fail");
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identical_inputs_render_nothing() {
        assert!(unified(Path::new("a.json"), "x\n", "x\n").is_empty());
    }

    #[test]
    fn a_decodable_diff_renders_exactly_as_before() {
        let out = unified(Path::new("a.json"), "old line\n", "new line\n");
        assert_eq!(
            out,
            b"--- a/a.json\n+++ b/a.json\n@@ -1 +1 @@\n-old line\n+new line\n"
        );
    }

    #[test]
    #[cfg(unix)]
    fn the_diff_header_preserves_the_path_bytes() {
        use std::ffi::OsStr;
        use std::os::unix::ffi::OsStrExt;

        let path = Path::new(OsStr::from_bytes(b"caf\xe9.md"));
        let out = unified(path, "old line\n", "new line\n");
        assert_eq!(
            out,
            b"--- a/caf\xe9.md\n+++ b/caf\xe9.md\n@@ -1 +1 @@\n-old line\n+new line\n"
        );
    }
}
