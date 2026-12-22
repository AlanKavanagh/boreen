use crate::layers::LayerContext;
use crate::util::sanitize_segment;
use anyhow::{anyhow, bail, Context, Result};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::process::Command;

/// Locate a Universal Ctags binary on Homebrew/local paths or PATH.
pub fn find_ctags(explicit: Option<&Path>) -> Result<PathBuf> {
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Some(p) = explicit {
        candidates.push(p.to_path_buf());
    }
    for var in ["BOREEN_CTAGS"] {
        if let Ok(path) = std::env::var(var) {
            if !path.trim().is_empty() {
                candidates.push(PathBuf::from(path));
            }
        }
    }
    for p in [
        "/opt/homebrew/bin/ctags",
        "/opt/homebrew/opt/universal-ctags/bin/ctags",
        "/usr/local/bin/ctags",
    ] {
        candidates.push(PathBuf::from(p));
    }
    if let Ok(path) = std::env::var("PATH") {
        for dir in std::env::split_paths(&path) {
            for name in ["ctags", "uctags"] {
                candidates.push(dir.join(name));
            }
        }
    }

    let mut seen: HashSet<String> = HashSet::new();
    let mut saw_non_universal = false;
    for candidate in candidates {
        let key = candidate.to_string_lossy().to_string();
        if !seen.insert(key) || !candidate.is_file() {
            continue;
        }
        match Command::new(&candidate).arg("--version").output() {
            Ok(out) => {
                let text = format!(
                    "{}\n{}",
                    String::from_utf8_lossy(&out.stdout),
                    String::from_utf8_lossy(&out.stderr)
                );
                if text.contains("Universal Ctags") {
                    return Ok(candidate);
                }
                saw_non_universal = true;
            }
            Err(_) => {}
        }
    }
    if saw_non_universal {
        bail!(
            "Universal Ctags is required to auto-generate ctags; only a legacy ctags was found. \
             Install it (e.g. `brew install universal-ctags`) or pass --base-ctags/--target-ctags / --ctags-bin"
        );
    }
    Err(anyhow!(
        "Universal Ctags not found. Install it (e.g. `brew install universal-ctags`) \
         or pass --base-ctags/--target-ctags / --ctags-bin"
    ))
}

fn extract_git_ref(repo: &Path, rev: &str, dest: &Path) -> Result<()> {
    std::fs::create_dir_all(dest)?;
    let archive = tempfile::Builder::new()
        .prefix("boreen-archive-")
        .suffix(".tar")
        .tempfile()
        .context("failed to create temporary archive file")?;
    let archive_path = archive.path();
    let out = Command::new("git")
        .args([
            "-C",
            repo.to_string_lossy().as_ref(),
            "archive",
            "--format=tar",
            "--output",
            archive_path.to_string_lossy().as_ref(),
            rev,
        ])
        .output()
        .context("failed to run git archive")?;
    if !out.status.success() {
        bail!(
            "git archive failed for repo {} at rev '{rev}': {}",
            repo.display(),
            String::from_utf8_lossy(&out.stderr).trim()
        );
    }
    let tar = Command::new("tar")
        .args([
            "xf",
            archive_path.to_string_lossy().as_ref(),
            "-C",
            dest.to_string_lossy().as_ref(),
        ])
        .output()
        .context("failed to run tar to extract git archive")?;
    if !tar.status.success() {
        bail!(
            "tar extraction failed: {}",
            String::from_utf8_lossy(&tar.stderr).trim()
        );
    }
    Ok(())
}

fn run_ctags(ctags: &Path, source_dir: &Path) -> Result<String> {
    let output = Command::new(ctags)
        .args([
            "-R",
            "--output-format=json",
            "--fields=+nKS",
            "--exclude=.git",
            "--exclude=target",
            "--exclude=node_modules",
            "--exclude=.venv",
            "--exclude=dist",
            "--exclude=build",
            "--exclude=.opencode",
            "--exclude=openspec",
            "--exclude=__pycache__",
            "-f",
            "-",
            ".",
        ])
        .current_dir(source_dir)
        .output()
        .with_context(|| format!("failed to run ctags at {}", ctags.display()))?;
    if !output.status.success() {
        bail!(
            "ctags failed in {}: {}",
            source_dir.display(),
            String::from_utf8_lossy(&output.stderr).trim()
        );
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

/// Run Universal Ctags over a working tree or a git revision's extracted tree.
pub fn generate_ctags_text(
    repo: &Path,
    rev: Option<&str>,
    ctags_bin: Option<&Path>,
) -> Result<String> {
    let ctags = find_ctags(ctags_bin)?;
    let work_rev = rev
        .map(str::trim)
        .filter(|r| !r.is_empty() && !r.eq_ignore_ascii_case("WORK"));
    if let Some(rev) = work_rev {
        let temp = tempfile::Builder::new()
            .prefix("boreen-tree-")
            .tempdir()
            .context("failed to create temporary directory for git archive")?;
        extract_git_ref(repo, rev, temp.path())?;
        run_ctags(&ctags, temp.path())
    } else {
        run_ctags(&ctags, repo)
    }
}

/// Parse `[package] name = "..."` from a root Cargo.toml, if present.
pub fn detect_root_package_name(repo: &Path) -> Option<String> {
    let text = std::fs::read_to_string(repo.join("Cargo.toml")).ok()?;
    let mut in_package = false;
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('[') {
            in_package = trimmed == "[package]";
            continue;
        }
        if in_package {
            if let Some((key, value)) = trimmed.split_once('=') {
                if key.trim() == "name" {
                    let name = value.trim().trim_matches('"').trim_matches('\'');
                    if !name.is_empty() {
                        return Some(name.to_string());
                    }
                }
            }
        }
    }
    None
}

/// Build the single-system repo/binary hierarchy context for layer derivation.
pub fn resolve_layer_context(
    repo: Option<&Path>,
    system_name_override: Option<&str>,
) -> LayerContext {
    let Some(repo) = repo else {
        return match system_name_override {
            Some(name) => LayerContext::new(name, "core"),
            None => LayerContext::default(),
        };
    };
    let canonical = std::fs::canonicalize(repo).unwrap_or_else(|_| repo.to_path_buf());
    let system = system_name_override
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .or_else(|| {
            canonical
                .file_name()
                .map(|n| sanitize_segment(&n.to_string_lossy()))
        })
        .unwrap_or_else(|| "repo".to_string());
    let root_container = detect_root_package_name(&canonical).unwrap_or_else(|| "core".to_string());
    LayerContext::new(system, root_container)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::OsString;
    use std::os::unix::fs::PermissionsExt;
    use std::sync::Mutex;

    static ENV_LOCK: Mutex<()> = Mutex::new(());

    struct EnvRestore {
        saved: Vec<(&'static str, Option<OsString>)>,
    }

    impl EnvRestore {
        fn capture(vars: &[&'static str]) -> Self {
            Self {
                saved: vars.iter().map(|v| (*v, std::env::var_os(v))).collect(),
            }
        }
    }

    impl Drop for EnvRestore {
        fn drop(&mut self) {
            for (key, value) in &self.saved {
                match value {
                    Some(v) => std::env::set_var(key, v),
                    None => std::env::remove_var(key),
                }
            }
        }
    }

    fn fake_ctags(dir: &Path) -> PathBuf {
        let path = dir.join("ctags");
        std::fs::write(&path, "#!/bin/sh\necho Universal Ctags\n").unwrap();
        let mut perms = std::fs::metadata(&path).unwrap().permissions();
        perms.set_mode(0o755);
        std::fs::set_permissions(&path, perms).unwrap();
        path
    }

    #[test]
    fn boreen_ctags_env_var_selects_binary() {
        let _lock = ENV_LOCK.lock().unwrap();
        let _restore = EnvRestore::capture(&["BOREEN_CTAGS", "C4PROF_CTAGS", "C4DIFF_CTAGS"]);
        std::env::remove_var("C4PROF_CTAGS");
        std::env::remove_var("C4DIFF_CTAGS");
        let dir = tempfile::tempdir().unwrap();
        let fake = fake_ctags(dir.path());
        std::env::set_var("BOREEN_CTAGS", &fake);
        assert_eq!(find_ctags(None).unwrap(), fake);
    }

    #[test]
    fn legacy_ctags_env_vars_are_ignored() {
        let _lock = ENV_LOCK.lock().unwrap();
        let _restore = EnvRestore::capture(&["BOREEN_CTAGS", "C4PROF_CTAGS", "C4DIFF_CTAGS"]);
        std::env::remove_var("BOREEN_CTAGS");
        let dir = tempfile::tempdir().unwrap();
        let fake = fake_ctags(dir.path());
        std::env::set_var("C4PROF_CTAGS", &fake);
        std::env::set_var("C4DIFF_CTAGS", &fake);
        let found = find_ctags(None).ok();
        assert_ne!(found.as_deref(), Some(fake.as_path()));
    }

    #[test]
    fn detects_package_name_from_cargo_toml() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            dir.path().join("Cargo.toml"),
            "[package]\nname = \"demo_core\"\nversion = \"0.1.0\"\n",
        )
        .unwrap();
        assert_eq!(
            detect_root_package_name(dir.path()).as_deref(),
            Some("demo_core")
        );
        assert_eq!(
            resolve_layer_context(Some(dir.path()), None).root_container,
            "demo_core"
        );
    }

    #[test]
    fn falls_back_without_cargo_toml() {
        let dir = tempfile::tempdir().unwrap();
        assert!(detect_root_package_name(dir.path()).is_none());
        let ctx = resolve_layer_context(Some(dir.path()), Some("my-system"));
        assert_eq!(ctx.system, "my-system");
        assert_eq!(ctx.root_container, "core");
    }
}
