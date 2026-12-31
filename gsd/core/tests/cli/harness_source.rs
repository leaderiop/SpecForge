//! The binary the suite runs is the source build (ADR 0395): its `--version` names the `gsd_core.wasm` it embeds, and
//! that file was not built after it. A plain build embeds the vendored `@gsd/core` and would pass the suite on the
//! blobs, not on the source under test; a binary older than the wasm embeds an earlier build of it. A child of
//! `harness.rs`.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;

/// What a source build's `--version` prints before the path of the `gsd_core.wasm` it embeds
/// (`crates/surfaces/cli/src/main.rs`).
const MARKER: &str = "source builtins: ";

/// `SPECFORGE_BIN`, checked once per test process to be the source build of the wasm on disk.
pub(super) fn specforge_bin() -> PathBuf {
    static CHECKED: OnceLock<Result<PathBuf, String>> = OnceLock::new();
    CHECKED
        .get_or_init(|| {
            let bin = super::required("SPECFORGE_BIN");
            let out = Command::new(&bin)
                .arg("--version")
                .output()
                .map_err(|why| format!("{} --version: {why}", bin.display()))?;
            source_build(&bin, &String::from_utf8_lossy(&out.stdout)).map(|()| bin)
        })
        .clone()
        .unwrap_or_else(|why| panic!("{why}; {}", super::HOW_TO_BUILD))
}

/// Why `bin`, whose `--version` printed `version`, is not the source build of the `gsd_core.wasm` on disk: it names
/// none, or that file cannot be read or was built after the binary.
fn source_build(bin: &Path, version: &str) -> Result<(), String> {
    let Some((_, named)) = version.trim_end().split_once(MARKER) else {
        return Err(format!(
            "SPECFORGE_BIN={} is not a source build: its --version names no embedded gsd_core.wasm ({})",
            bin.display(),
            version.trim()
        ));
    };
    let core = Path::new(named.strip_suffix(')').unwrap_or(named));
    let modified = |p: &Path| std::fs::metadata(p).and_then(|m| m.modified());
    match (modified(bin), modified(core)) {
        (Ok(built), Ok(wasm)) if wasm <= built => Ok(()),
        (Ok(_), Ok(_)) => Err(format!(
            "SPECFORGE_BIN={} embeds an earlier build of {}: build the binary again",
            bin.display(),
            core.display()
        )),
        (Err(why), _) | (_, Err(why)) => Err(format!(
            "SPECFORGE_BIN={} embeds {}, which cannot be read: {why}",
            bin.display(),
            core.display()
        )),
    }
}

/// The places under `root` that read `SPECFORGE_BIN` from the environment or name it as a string, `path:line`: the
/// `.rs` files of each `tests/` directory but this one, which holds the one read.
#[cfg(test)]
fn direct_reads(root: &Path) -> Vec<String> {
    fn walk(dir: &Path, files: &mut Vec<PathBuf>) {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() && entry.file_name() != "target" {
                walk(&path, files);
            } else if path.extension().is_some_and(|e| e == "rs") {
                files.push(path);
            }
        }
    }
    let mut files = Vec::new();
    walk(root, &mut files);
    files.sort();
    let mut hits = Vec::new();
    for file in files {
        let rel = file.strip_prefix(root).unwrap_or(&file);
        let in_tests = rel.components().any(|c| c.as_os_str() == "tests");
        if !in_tests || rel.ends_with("tests/cli/harness_source.rs") {
            continue;
        }
        let text = std::fs::read_to_string(&file).unwrap_or_default();
        for (k, line) in text.lines().enumerate() {
            let quoted = line.contains(concat!('"', "SPECFORGE_BIN", '"'));
            let read = line.contains("env::var") && line.contains("SPECFORGE_BIN");
            if quoted || read {
                hits.push(format!("{}:{}", rel.display(), k + 1));
            }
        }
    }
    hits
}

#[cfg(test)]
mod tests {
    use super::{direct_reads, source_build};

    /// Every gsd test reaches the binary through `specforge_bin`, so none runs a plain or stale build unchecked; a
    /// planted read in a temp tree is found, the positive control.
    #[test]
    fn no_test_reads_the_binary_past_the_harness() {
        let gsd = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        assert_eq!(direct_reads(&gsd), Vec::<String>::new());
        let dir = std::path::Path::new(env!("CARGO_TARGET_TMPDIR"))
            .join(format!("harness-reads-{}", env!("CARGO_PKG_NAME")));
        let _ = std::fs::remove_dir_all(&dir);
        for (file, text) in [
            (
                "x/tests/cli/a.rs",
                "let b = std::env::var_os(\n    \"SPECFORGE_BIN\",\n);\n",
            ),
            (
                "x/tests/b.rs",
                "let b = std::env::var(BIN_SPECFORGE_BIN);\n",
            ),
            (
                "x/tests/cli/harness_source.rs",
                "required(\"SPECFORGE_BIN\")\n",
            ),
            ("x/src/c.rs", "std::env::var_os(\"SPECFORGE_BIN\")\n"),
            ("x/tests/d.rs", "/// `SPECFORGE_BIN` is the binary\n"),
        ] {
            let path = dir.join(file);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }
        assert_eq!(direct_reads(&dir), ["x/tests/b.rs:1", "x/tests/cli/a.rs:2"]);
    }

    #[test]
    fn a_plain_or_stale_binary_is_refused() {
        // each crate that includes the harness runs this test: its own directory
        let dir = std::path::Path::new(env!("CARGO_TARGET_TMPDIR"))
            .join(format!("harness-source-{}", env!("CARGO_PKG_NAME")));
        std::fs::create_dir_all(&dir).unwrap();
        let (bin, core) = (dir.join("specforge"), dir.join("gsd_core.wasm"));
        std::fs::write(&core, "wasm").unwrap();
        std::fs::write(&bin, "binary").unwrap();
        let plain = source_build(&bin, "specforge 0.3.0 (abc1234, protocol 2.0.0)\n").unwrap_err();
        assert!(plain.contains("is not a source build"), "{plain}");
        let source = format!(
            "specforge 0.3.0 (abc1234, protocol 2.0.0, source builtins: {})\n",
            core.display()
        );
        assert_eq!(source_build(&bin, &source), Ok(()));
        let later = std::fs::File::options().write(true).open(&core).unwrap();
        let after = std::fs::metadata(&bin).unwrap().modified().unwrap()
            + std::time::Duration::from_secs(60);
        later.set_modified(after).unwrap();
        let stale = source_build(&bin, &source).unwrap_err();
        assert!(stale.contains("embeds an earlier build"), "{stale}");
        let gone = source.replace("gsd_core.wasm", "nothing.wasm");
        assert!(
            source_build(&bin, &gone)
                .unwrap_err()
                .contains("cannot be read")
        );
    }
}
