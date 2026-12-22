use std::path::PathBuf;
use std::process::Command;

#[test]
fn node_view_logic_tests_pass() {
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let tests_dir = manifest_dir.join("tests/js");
    let mut files: Vec<PathBuf> = std::fs::read_dir(&tests_dir)
        .expect("read tests/js")
        .filter_map(|entry| entry.ok().map(|e| e.path()))
        .filter(|path| path.to_string_lossy().ends_with(".test.js"))
        .collect();
    files.sort();
    assert!(!files.is_empty(), "no JS test files found in {}", tests_dir.display());
    let output = Command::new("node")
        .arg("--test")
        .args(files.iter().map(|p| p.as_os_str()))
        .current_dir(&manifest_dir)
        .output()
        .unwrap_or_else(|err| panic!("node is required for the diagram JS tests and failed to start: {err}"));
    assert!(
        output.status.success(),
        "node view tests failed\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}
