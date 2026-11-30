//! Render `prim explain`'s output: the `.editorconfig` settings that apply
//! to one file, and where each came from (story C2).

use std::io::Write;
use std::path::Path;

use crate::machine_path;
use crate::provenance::{self, ResolvedSetting, SettingOrigin};

/// Render `settings` for `path` as plain-text `key = value  (origin)` lines,
/// one per setting, in the order [`crate::editorconfig::Resolver::explain`]
/// produced them. On Unix, the subject and origin paths keep their raw bytes.
pub fn render(path: &Path, settings: &[ResolvedSetting]) -> Vec<u8> {
    let width = settings
        .iter()
        .map(|setting| setting.key.len())
        .max()
        .unwrap_or(0);

    let mut out = Vec::new();
    machine_path::append_bytes(&mut out, path);
    out.push(b'\n');
    for setting in settings {
        write!(out, "  {:width$} = {:<10} (", setting.key, setting.value)
            .expect("writing to a byte buffer cannot fail");
        match &setting.origin {
            SettingOrigin::Default => out.extend_from_slice(b"prim's default"),
            written => provenance::append_location(&mut out, written),
        }
        out.extend_from_slice(b")\n");
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_decodable_explanation_renders_exactly_as_before() {
        let settings = [
            ResolvedSetting {
                key: "end_of_line",
                value: "lf".into(),
                origin: SettingOrigin::Default,
            },
            ResolvedSetting {
                key: "indent_size",
                value: "2".into(),
                origin: SettingOrigin::EditorConfig {
                    file: ".editorconfig".into(),
                    line: 3,
                    section: Some("[*.json]".into()),
                },
            },
        ];
        assert_eq!(
            render(Path::new("a.json"), &settings),
            concat!(
                "a.json\n",
                "  end_of_line = lf         (prim's default)\n",
                "  indent_size = 2          (.editorconfig:3 [*.json])\n"
            )
            .as_bytes()
        );
    }

    #[test]
    #[cfg(unix)]
    fn the_explain_subject_preserves_the_path_bytes() {
        use std::ffi::OsStr;
        use std::os::unix::ffi::OsStrExt;

        let path = Path::new(OsStr::from_bytes(b"caf\xe9.md"));
        assert_eq!(render(path, &[]), b"caf\xe9.md\n");
    }

    #[test]
    #[cfg(unix)]
    fn the_explain_origin_preserves_the_path_bytes() {
        use std::ffi::OsStr;
        use std::os::unix::ffi::OsStrExt;

        let settings = [ResolvedSetting {
            key: "indent_size",
            value: "2".into(),
            origin: SettingOrigin::EditorConfig {
                file: OsStr::from_bytes(b"caf\xe9.md/.editorconfig").into(),
                line: 3,
                section: Some("[*.md]".into()),
            },
        }];
        assert_eq!(
            render(Path::new("a.md"), &settings),
            b"a.md\n  indent_size = 2          (caf\xe9.md/.editorconfig:3 [*.md])\n"
        );
    }
}
