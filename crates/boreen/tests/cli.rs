use serde_json::Value;
use std::path::Path;
use std::process::{Command, Output};

fn bin() -> &'static str {
    env!("CARGO_BIN_EXE_boreen")
}

fn write_fixture(dir: &Path) {
    std::fs::write(dir.join("base.folded"), "create_order;verify_payment 3\n").unwrap();
    std::fs::write(
        dir.join("target.folded"),
        "create_order;run_job 5\nrun_job;verify_payment 2\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("base.ctags.json"),
        concat!(
            "{\"_type\":\"tag\",\"name\":\"create_order\",\"path\":\"src/api/orders/orders.py\",\"line\":3,\"kind\":\"function\"}\n",
            "{\"_type\":\"tag\",\"name\":\"verify_payment\",\"path\":\"src/api/auth/auth.py\",\"line\":8,\"kind\":\"function\"}\n"
        ),
    )
    .unwrap();
    std::fs::write(
        dir.join("target.ctags.json"),
        concat!(
            "{\"_type\":\"tag\",\"name\":\"create_order\",\"path\":\"src/api/orders/orders.py\",\"line\":3,\"kind\":\"function\"}\n",
            "{\"_type\":\"tag\",\"name\":\"verify_payment\",\"path\":\"src/api/auth/auth.py\",\"line\":8,\"kind\":\"function\"}\n",
            "{\"_type\":\"tag\",\"name\":\"run_job\",\"path\":\"billing-service/src/jobs/jobs.rs\",\"line\":4,\"kind\":\"function\"}\n"
        ),
    )
    .unwrap();
}

fn run_no_path(cwd: &Path, args: &[&str]) -> Output {
    Command::new(bin())
        .args(args)
        .current_dir(cwd)
        .env("PATH", "")
        .output()
        .unwrap()
}

fn extract_model(html: &str) -> Value {
    let marker = "id=\"boreen-profile-diff\">";
    let start = html.find(marker).expect("model script marker") + marker.len();
    let end = html[start..]
        .find("</script>")
        .map(|i| start + i)
        .expect("model script end");
    serde_json::from_str(&html[start..end]).expect("embedded model JSON")
}

fn explicit_diff(out_html: &str, extra: &[&str]) -> Vec<String> {
    let mut args = vec![
        "diff".to_string(),
        "base.folded".to_string(),
        "target.folded".to_string(),
        "--base-ctags".to_string(),
        "base.ctags.json".to_string(),
        "--target-ctags".to_string(),
        "target.ctags.json".to_string(),
        "--html".to_string(),
        out_html.to_string(),
    ];
    args.extend(extra.iter().map(|s| s.to_string()));
    args
}

#[test]
fn generates_deterministic_html_and_json_without_git_or_config() {
    let dir = tempfile::tempdir().unwrap();
    write_fixture(dir.path());
    assert!(!dir.path().join(".git").exists());
    assert!(!dir.path().join("c4.yml").exists());

    let out1 = dir.path().join("nested/diagram1.html");
    let json1 = dir.path().join("nested/model1.json");
    let mut args = explicit_diff(out1.to_str().unwrap(), &[]);
    args.extend(["--json".to_string(), json1.to_str().unwrap().to_string()]);
    let arg_refs: Vec<&str> = args.iter().map(String::as_str).collect();
    let output = run_no_path(dir.path(), &arg_refs);
    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let html1 = std::fs::read_to_string(&out1).unwrap();
    let json_text = std::fs::read_to_string(&json1).unwrap();
    assert!(html1.starts_with("<!DOCTYPE html>"));
    assert!(html1.contains("id=\"graph\""));
    assert!(html1.contains("id=\"brief\""));
    assert!(html1.contains("id=\"triage\""));
    assert!(html1.contains("id=\"empty-state\" hidden>"));
    assert!(!html1.contains("<script src="));
    assert!(!html1.contains("<link "));

    let model = extract_model(&html1);
    let json_model: Value = serde_json::from_str(&json_text).unwrap();
    assert_eq!(model, json_model);
    assert_eq!(model["schema_version"], 1);
    assert_eq!(model["inputs"]["base_profile"], "base.folded");
    assert_eq!(model["inputs"]["target_profile"], "target.folded");
    assert_eq!(model["inputs"]["base_ctags"], "base.ctags.json");
    assert_eq!(model["inputs"]["target_ctags"], "target.ctags.json");
    assert_eq!(model["defaults"]["hide_tests"], true);
    assert_eq!(model["defaults"]["materiality_pct"], 1.0);
    assert_eq!(model["summary"]["base_samples"], 3);
    assert_eq!(model["summary"]["target_samples"], 7);
    assert_eq!(model["summary"]["base_symbols"], 2);
    assert_eq!(model["summary"]["target_symbols"], 3);
    let applicable: Vec<&str> = model["applicable_layers"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_str().unwrap())
        .collect();
    assert_eq!(applicable, vec!["container", "component", "symbol"]);

    let symbol_edges_added = model["layers"]["symbol"]["edges_added"].as_array().unwrap();
    assert!(symbol_edges_added.iter().any(|e| {
        e["from"] == "repo:core:orders::create_order"
            && e["to"] == "repo:billing-service:jobs::run_job"
            && e["change"] == "added"
            && e["weight_target"] == 5
            && e["weight_base"] == 0
    }));
    assert!(symbol_edges_added.iter().any(|e| {
        e["from"] == "repo:billing-service:jobs::run_job"
            && e["to"] == "repo:core:auth::verify_payment"
            && e["weight_target"] == 2
    }));
    let symbol_edges_removed = model["layers"]["symbol"]["edges_removed"]
        .as_array()
        .unwrap();
    assert!(symbol_edges_removed.iter().any(|e| {
        e["from"] == "repo:core:orders::create_order"
            && e["to"] == "repo:core:auth::verify_payment"
            && e["weight_base"] == 3
    }));
    let component_edges_added = model["layers"]["component"]["edges_added"]
        .as_array()
        .unwrap();
    assert!(component_edges_added
        .iter()
        .any(|e| { e["from"] == "repo:core:orders" && e["to"] == "repo:billing-service:jobs" }));
    let container_edges_added = model["layers"]["container"]["edges_added"]
        .as_array()
        .unwrap();
    assert!(container_edges_added
        .iter()
        .any(|e| e["from"] == "repo:core" && e["to"] == "repo:billing-service"));
    assert_eq!(model["layers"]["system"]["applicable"], false);
    assert_eq!(model["summary"]["symbol_nodes_added"], 1);
    assert_eq!(model["summary"]["symbol_edges_added"], 2);
    assert_eq!(model["summary"]["symbol_edges_removed"], 1);

    // Determinism with a second output path.
    let out2 = dir.path().join("diagram2.html");
    let args2 = explicit_diff(out2.to_str().unwrap(), &[]);
    let arg_refs2: Vec<&str> = args2.iter().map(String::as_str).collect();
    let output2 = run_no_path(dir.path(), &arg_refs2);
    assert!(output2.status.success());
    assert_eq!(html1, std::fs::read_to_string(&out2).unwrap());

    // Default output is boreen-diff.html in cwd.
    let output3 = run_no_path(
        dir.path(),
        &[
            "diff",
            "base.folded",
            "target.folded",
            "--base-ctags",
            "base.ctags.json",
            "--target-ctags",
            "target.ctags.json",
        ],
    );
    assert!(output3.status.success());
    assert!(dir.path().join("boreen-diff.html").is_file());

    // --html - writes the same HTML to stdout.
    let args4 = explicit_diff("-", &[]);
    let arg_refs4: Vec<&str> = args4.iter().map(String::as_str).collect();
    let output4 = run_no_path(dir.path(), &arg_refs4);
    assert!(output4.status.success());
    assert_eq!(String::from_utf8(output4.stdout).unwrap(), html1);

    // --json - writes only JSON (no implicit html file).
    let out_json = dir.path().join("stdout.json");
    let args5: Vec<String> = vec![
        "diff".into(),
        "base.folded".into(),
        "target.folded".into(),
        "--base-ctags".into(),
        "base.ctags.json".into(),
        "--target-ctags".into(),
        "target.ctags.json".into(),
        "--json".into(),
        "-".into(),
    ];
    let arg_refs5: Vec<&str> = args5.iter().map(String::as_str).collect();
    let output5 = run_no_path(dir.path(), &arg_refs5);
    assert!(output5.status.success());
    std::fs::write(&out_json, &output5.stdout).unwrap();
    let parsed_json: Value = serde_json::from_slice(&output5.stdout).unwrap();
    assert_eq!(parsed_json["schema_version"], 1);
}

#[test]
fn hide_tests_and_materiality_defaults_are_serialized() {
    let dir = tempfile::tempdir().unwrap();
    write_fixture(dir.path());
    let out = dir.path().join("opts.html");
    let json_path = dir.path().join("opts.json");
    let args = explicit_diff(
        out.to_str().unwrap(),
        &[
            "--hide-tests",
            "--min-share",
            "2.5",
            "--base-capture",
            "sample 1ms on HEAD~10",
            "--target-capture",
            "sample 1ms on HEAD",
            "--json",
            json_path.to_str().unwrap(),
        ],
    );
    let refs: Vec<&str> = args.iter().map(String::as_str).collect();
    let output = run_no_path(dir.path(), &refs);
    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let model = extract_model(&std::fs::read_to_string(&out).unwrap());
    assert_eq!(model["defaults"]["hide_tests"], true);
    assert_eq!(model["defaults"]["materiality_pct"], 2.5);
    assert_eq!(model["inputs"]["base_capture"], "sample 1ms on HEAD~10");
    assert_eq!(model["inputs"]["target_capture"], "sample 1ms on HEAD");
}

#[test]
fn show_tests_opts_out_of_default_hiding_and_conflicts_with_hide_tests() {
    let dir = tempfile::tempdir().unwrap();
    write_fixture(dir.path());
    let out = dir.path().join("show-tests.html");
    let json_path = dir.path().join("show-tests.json");
    let args = explicit_diff(
        out.to_str().unwrap(),
        &[
            "--show-tests",
            "--json",
            json_path.to_str().unwrap(),
        ],
    );
    let refs: Vec<&str> = args.iter().map(String::as_str).collect();
    let output = run_no_path(dir.path(), &refs);
    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let model = extract_model(&std::fs::read_to_string(&out).unwrap());
    assert_eq!(model["defaults"]["hide_tests"], false);

    let conflict = explicit_diff(
        out.to_str().unwrap(),
        &["--show-tests", "--hide-tests"],
    );
    let conflict_refs: Vec<&str> = conflict.iter().map(String::as_str).collect();
    let conflict_output = run_no_path(dir.path(), &conflict_refs);
    assert!(!conflict_output.status.success());
    let stderr = String::from_utf8_lossy(&conflict_output.stderr);
    assert!(
        stderr.contains("cannot be used with"),
        "stderr: {stderr}"
    );
}

#[test]
fn auto_generates_ctags_from_repo_and_system_context() {
    if boreen::tool_input::find_ctags(None).is_err() {
        eprintln!("skipping auto-ctags test: Universal Ctags not available");
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(
        dir.path().join("Cargo.toml"),
        "[package]\nname = \"demo_core\"\nversion = \"0.1.0\"\n",
    )
    .unwrap();
    std::fs::create_dir_all(dir.path().join("src")).unwrap();
    std::fs::write(
        dir.path().join("src/orders.py"),
        "def create_order(user):\n    return user\n",
    )
    .unwrap();
    std::fs::write(
        dir.path().join("src/jobs.py"),
        "def run_job(order):\n    return order\n",
    )
    .unwrap();
    std::fs::write(dir.path().join("base.folded"), "create_order 3\n").unwrap();
    std::fs::write(dir.path().join("target.folded"), "create_order;run_job 5\n").unwrap();
    let output = Command::new(bin())
        .args([
            "diff",
            "base.folded",
            "target.folded",
            "--repo",
            ".",
            "--system-name",
            "acme",
            "--html",
            "auto.html",
            "--json",
            "auto.json",
        ])
        .current_dir(dir.path())
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let model: Value =
        serde_json::from_str(&std::fs::read_to_string(dir.path().join("auto.json")).unwrap())
            .unwrap();
    let base_ctags = model["inputs"]["base_ctags"].as_str().unwrap();
    assert!(base_ctags.starts_with("auto:"), "{base_ctags}");
    assert!(model["inputs"]["base_ctags"]
        .as_str()
        .unwrap()
        .contains("@WORK"));
    let sym_edges = model["layers"]["symbol"]["edges_added"].as_array().unwrap();
    assert!(sym_edges.iter().any(|e| {
        e["from"] == "acme:demo_core:orders::create_order"
            && e["to"] == "acme:demo_core:jobs::run_job"
    }));
}

#[test]
fn identical_profiles_render_empty_state() {
    let dir = tempfile::tempdir().unwrap();
    write_fixture(dir.path());
    let output = run_no_path(
        dir.path(),
        &[
            "diff",
            "base.folded",
            "base.folded",
            "--base-ctags",
            "base.ctags.json",
            "--target-ctags",
            "base.ctags.json",
            "--html",
            "same.html",
        ],
    );
    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let html = std::fs::read_to_string(dir.path().join("same.html")).unwrap();
    assert!(html.contains(
        "id=\"empty-state\"><span id=\"empty-state-text\">No profile-observed changes."
    ));
    let model = extract_model(&html);
    assert_eq!(model["applicable_layers"], serde_json::json!([]));
    assert!(model["layers"]
        .as_object()
        .unwrap()
        .values()
        .all(|layer| layer["applicable"] == false));
}

#[test]
fn missing_and_malformed_inputs_error_with_side_and_location() {
    let dir = tempfile::tempdir().unwrap();
    write_fixture(dir.path());

    let missing = run_no_path(
        dir.path(),
        &[
            "diff",
            "missing.folded",
            "target.folded",
            "--base-ctags",
            "base.ctags.json",
            "--target-ctags",
            "target.ctags.json",
        ],
    );
    assert!(!missing.status.success());
    let stderr = String::from_utf8_lossy(&missing.stderr);
    assert!(stderr.contains("base profile"), "stderr: {stderr}");
    assert!(stderr.contains("missing.folded"), "stderr: {stderr}");

    std::fs::write(dir.path().join("bad.folded"), "a;b 1\na;b nope\n").unwrap();
    let bad_profile = run_no_path(
        dir.path(),
        &[
            "diff",
            "base.folded",
            "bad.folded",
            "--base-ctags",
            "base.ctags.json",
            "--target-ctags",
            "target.ctags.json",
        ],
    );
    assert!(!bad_profile.status.success());
    let stderr = String::from_utf8_lossy(&bad_profile.stderr);
    assert!(stderr.contains("target profile"), "stderr: {stderr}");
    assert!(stderr.contains("line 2"), "stderr: {stderr}");

    std::fs::write(
        dir.path().join("bad.ctags.json"),
        "{\"name\":\"a\",\"path\":\"a.py\"}\nnot-json\n",
    )
    .unwrap();
    let bad_ctags = run_no_path(
        dir.path(),
        &[
            "diff",
            "base.folded",
            "target.folded",
            "--base-ctags",
            "bad.ctags.json",
            "--target-ctags",
            "target.ctags.json",
        ],
    );
    assert!(!bad_ctags.status.success());
    let stderr = String::from_utf8_lossy(&bad_ctags.stderr);
    assert!(stderr.contains("base ctags"), "stderr: {stderr}");
    assert!(stderr.contains("line 2"), "stderr: {stderr}");

    let missing_ctags = run_no_path(
        dir.path(),
        &[
            "diff",
            "base.folded",
            "target.folded",
            "--base-ctags",
            "base.ctags.json",
            "--target-ctags",
            "missing.ctags.json",
        ],
    );
    assert!(!missing_ctags.status.success());
    let stderr = String::from_utf8_lossy(&missing_ctags.stderr);
    assert!(stderr.contains("target ctags"), "stderr: {stderr}");

    // Missing both ctags and repo path errors cleanly.
    let no_ctags = run_no_path(
        dir.path(),
        &["diff", "base.folded", "target.folded", "--json", "x.json"],
    );
    assert!(!no_ctags.status.success());
    let stderr = String::from_utf8_lossy(&no_ctags.stderr);
    assert!(stderr.contains("ctags"), "stderr: {stderr}");
}

#[test]
fn no_coverage_flags_keep_output_deterministic_and_free_of_coverage_keys() {
    let dir = tempfile::tempdir().unwrap();
    write_fixture(dir.path());

    let html1 = dir.path().join("no_cov1.html");
    let json1 = dir.path().join("no_cov1.json");
    let args1 = explicit_diff(
        html1.to_str().unwrap(),
        &["--json", json1.to_str().unwrap()],
    );
    let refs1: Vec<&str> = args1.iter().map(String::as_str).collect();
    let out1 = run_no_path(dir.path(), &refs1);
    assert!(
        out1.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&out1.stderr)
    );

    let html2 = dir.path().join("no_cov2.html");
    let json2 = dir.path().join("no_cov2.json");
    let args2 = explicit_diff(
        html2.to_str().unwrap(),
        &["--json", json2.to_str().unwrap()],
    );
    let refs2: Vec<&str> = args2.iter().map(String::as_str).collect();
    let out2 = run_no_path(dir.path(), &refs2);
    assert!(out2.status.success());

    let html_text1 = std::fs::read_to_string(&html1).unwrap();
    let html_text2 = std::fs::read_to_string(&html2).unwrap();
    let json_text1 = std::fs::read_to_string(&json1).unwrap();
    let json_text2 = std::fs::read_to_string(&json2).unwrap();
    assert_eq!(html_text1, html_text2);
    assert_eq!(json_text1, json_text2);
    assert!(!json_text1.contains("coverage"), "{json_text1}");
    let model: Value = serde_json::from_str(&json_text1).unwrap();
    assert!(model["summary"].get("coverage").is_none());
    assert!(model["inputs"].get("base_coverage").is_none());
    assert!(model["inputs"].get("target_coverage").is_none());
    assert!(html_text1.contains("id=\"coverage-filter\" hidden"));
    let embedded = extract_model(&html_text1);
    assert!(embedded["summary"].get("coverage").is_none());
}

#[test]
fn target_only_coverage_annotates_target_model_and_is_deterministic() {
    let dir = tempfile::tempdir().unwrap();
    write_fixture(dir.path());
    std::fs::write(
        dir.path().join("target.info"),
        concat!(
            "SF:src/api/orders/orders.py\nDA:4,1\nend_of_record\n",
            "SF:src/api/auth/auth.py\nDA:9,0\nend_of_record\n",
            "SF:billing-service/src/jobs/jobs.rs\nDA:5,2\nend_of_record\n"
        ),
    )
    .unwrap();

    let html1 = dir.path().join("cov1.html");
    let json1 = dir.path().join("cov1.json");
    let args1 = explicit_diff(
        html1.to_str().unwrap(),
        &[
            "--target-coverage",
            "target.info",
            "--json",
            json1.to_str().unwrap(),
        ],
    );
    let refs1: Vec<&str> = args1.iter().map(String::as_str).collect();
    let out1 = run_no_path(dir.path(), &refs1);
    assert!(
        out1.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&out1.stderr)
    );

    let html_text = std::fs::read_to_string(&html1).unwrap();
    let json_text = std::fs::read_to_string(&json1).unwrap();
    let model: Value = serde_json::from_str(&json_text).unwrap();
    assert_eq!(extract_model(&html_text), model);
    assert_eq!(model["inputs"]["target_coverage"], "target.info");
    assert!(model["inputs"].get("base_coverage").is_none());

    let summary_cov = &model["summary"]["coverage"];
    assert!(summary_cov.get("base").is_none());
    assert_eq!(summary_cov["target"]["covered_lines"], 2);
    assert_eq!(summary_cov["target"]["total_lines"], 3);
    assert_eq!(summary_cov["target"]["matched_files"], 3);
    assert_eq!(summary_cov["target"]["unmatched_files"], 0);

    let symbol_nodes = model["layers"]["symbol"]["nodes"].as_array().unwrap();
    let run_job = symbol_nodes
        .iter()
        .find(|n| n["id"] == "repo:billing-service:jobs::run_job")
        .unwrap();
    assert_eq!(run_job["change"], "added");
    assert_eq!(run_job["coverage_target"]["status"], "covered");
    assert_eq!(run_job["coverage_target"]["covered_lines"], 1);
    assert_eq!(run_job["coverage_target"]["total_lines"], 1);
    assert!(run_job.get("coverage_base").is_none());

    let added_edges = model["layers"]["symbol"]["edges_added"].as_array().unwrap();
    let covered_edge = added_edges
        .iter()
        .find(|e| {
            e["from"] == "repo:core:orders::create_order"
                && e["to"] == "repo:billing-service:jobs::run_job"
        })
        .unwrap();
    assert_eq!(covered_edge["coverage"]["status"], "covered");
    assert_eq!(covered_edge["coverage"]["from_status"], "covered");
    assert_eq!(covered_edge["coverage"]["to_status"], "covered");
    let uncovered_edge = added_edges
        .iter()
        .find(|e| {
            e["from"] == "repo:billing-service:jobs::run_job"
                && e["to"] == "repo:core:auth::verify_payment"
        })
        .unwrap();
    assert_eq!(uncovered_edge["coverage"]["status"], "uncovered");

    let removed_edges = model["layers"]["symbol"]["edges_removed"]
        .as_array()
        .unwrap();
    assert!(removed_edges.iter().all(|e| e.get("coverage").is_none()));

    assert!(html_text.contains("Uncovered/partial only"));
    assert!(html_text.contains("coverage-pill"));
    assert!(html_text.contains("Coverage summary"));

    // Deterministic HTML and JSON with coverage inputs.
    let html2 = dir.path().join("cov2.html");
    let json2 = dir.path().join("cov2.json");
    let args2 = explicit_diff(
        html2.to_str().unwrap(),
        &[
            "--target-coverage",
            "target.info",
            "--json",
            json2.to_str().unwrap(),
        ],
    );
    let refs2: Vec<&str> = args2.iter().map(String::as_str).collect();
    let out2 = run_no_path(dir.path(), &refs2);
    assert!(out2.status.success());
    assert_eq!(html_text, std::fs::read_to_string(&html2).unwrap());
    assert_eq!(json_text, std::fs::read_to_string(&json2).unwrap());
}

#[test]
fn coverage_read_and_parse_errors_name_side_path_and_line() {
    let dir = tempfile::tempdir().unwrap();
    write_fixture(dir.path());

    let missing_base = run_no_path(
        dir.path(),
        &[
            "diff",
            "base.folded",
            "target.folded",
            "--base-ctags",
            "base.ctags.json",
            "--target-ctags",
            "target.ctags.json",
            "--base-coverage",
            "missing-base.info",
            "--html",
            "x.html",
        ],
    );
    assert!(!missing_base.status.success());
    let stderr = String::from_utf8_lossy(&missing_base.stderr);
    assert!(stderr.contains("base coverage"), "stderr: {stderr}");
    assert!(stderr.contains("missing-base.info"), "stderr: {stderr}");

    let missing_target = run_no_path(
        dir.path(),
        &[
            "diff",
            "base.folded",
            "target.folded",
            "--base-ctags",
            "base.ctags.json",
            "--target-ctags",
            "target.ctags.json",
            "--target-coverage",
            "missing-target.info",
            "--html",
            "x.html",
        ],
    );
    assert!(!missing_target.status.success());
    let stderr = String::from_utf8_lossy(&missing_target.stderr);
    assert!(stderr.contains("target coverage"), "stderr: {stderr}");
    assert!(stderr.contains("missing-target.info"), "stderr: {stderr}");

    std::fs::write(
        dir.path().join("bad-target.info"),
        "SF:src/api/orders/orders.py\nDA:not-a-line,4\n",
    )
    .unwrap();
    let bad_target = run_no_path(
        dir.path(),
        &[
            "diff",
            "base.folded",
            "target.folded",
            "--base-ctags",
            "base.ctags.json",
            "--target-ctags",
            "target.ctags.json",
            "--target-coverage",
            "bad-target.info",
            "--html",
            "x.html",
        ],
    );
    assert!(!bad_target.status.success());
    let stderr = String::from_utf8_lossy(&bad_target.stderr);
    assert!(stderr.contains("target coverage"), "stderr: {stderr}");
    assert!(stderr.contains("bad-target.info"), "stderr: {stderr}");
    assert!(stderr.contains("line 2"), "stderr: {stderr}");

    std::fs::write(
        dir.path().join("bad-base.info"),
        "SF:src/api/orders/orders.py\nDA:1,1\nDA:2,1\nDA:3,1\nFNDA:abc,create_order\n",
    )
    .unwrap();
    let bad_base = run_no_path(
        dir.path(),
        &[
            "diff",
            "base.folded",
            "target.folded",
            "--base-ctags",
            "base.ctags.json",
            "--target-ctags",
            "target.ctags.json",
            "--base-coverage",
            "bad-base.info",
            "--html",
            "x.html",
        ],
    );
    assert!(!bad_base.status.success());
    let stderr = String::from_utf8_lossy(&bad_base.stderr);
    assert!(stderr.contains("base coverage"), "stderr: {stderr}");
    assert!(stderr.contains("bad-base.info"), "stderr: {stderr}");
    assert!(stderr.contains("line 5"), "stderr: {stderr}");
}

#[test]
fn standalone_help_and_rejected_legacy_commands() {
    let dir = tempfile::tempdir().unwrap();
    let old = run_no_path(
        dir.path(),
        &["snapshot", "--ref", "WORK", "--out", "x.json"],
    );
    assert!(!old.status.success());
    let help = Command::new(bin()).arg("--help").output().unwrap();
    assert!(help.status.success());
    let text = String::from_utf8_lossy(&help.stdout);
    assert!(text.contains("diff"), "help: {text}");
    let diff_help = Command::new(bin())
        .args(["diff", "--help"])
        .output()
        .unwrap();
    assert!(diff_help.status.success());
    let dtext = String::from_utf8_lossy(&diff_help.stdout);
    for flag in [
        "--base-format",
        "--target-format",
        "--repo",
        "--base-ctags",
        "--target-ctags",
        "--base-rev",
        "--target-rev",
        "--html",
        "--json",
        "--hide-tests",
        "--show-tests",
        "--min-share",
        "--base-capture",
        "--target-capture",
        "--base-coverage",
        "--target-coverage",
        "--system-name",
    ] {
        assert!(dtext.contains(flag), "diff help missing {flag}: {dtext}");
    }
    for removed in ["snapshot", "serve", "lsp", "mcp"] {
        assert!(!text.contains(&format!(" {removed} ")), "help: {text}");
    }
    assert!(text.contains("profile captures"), "help: {text}");
    for id in [
        "folded",
        "pprof",
        "cpuprofile",
        "speedscope",
        "perf-script",
        "jfr-json",
    ] {
        assert!(
            dtext.contains(id),
            "diff help missing adapter id {id}: {dtext}"
        );
    }
    assert!(
        dtext.contains("auto-detected when omitted"),
        "diff help: {dtext}"
    );
    assert!(
        dtext.contains("Optional Universal Ctags JSON"),
        "diff help: {dtext}"
    );
    assert!(dtext.contains("when needed"), "diff help: {dtext}");
}

#[test]
fn risk_scores_serialize_across_layers_without_coverage() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("base.folded"), "# empty profile\n").unwrap();
    std::fs::write(
        dir.path().join("target.folded"),
        "create_order;verify_payment 3\n",
    )
    .unwrap();
    let ctags = concat!(
        "{\"_type\":\"tag\",\"name\":\"create_order\",\"path\":\"src/api/orders.py\",\"line\":1,\"kind\":\"function\"}\n",
        "{\"_type\":\"tag\",\"name\":\"verify_payment\",\"path\":\"tests/test_orders.py\",\"line\":1,\"kind\":\"function\"}\n"
    );
    std::fs::write(dir.path().join("base.ctags.json"), ctags).unwrap();
    std::fs::write(dir.path().join("target.ctags.json"), ctags).unwrap();

    let html1 = dir.path().join("risk1.html");
    let json1 = dir.path().join("risk1.json");
    let args1 = explicit_diff(
        html1.to_str().unwrap(),
        &["--json", json1.to_str().unwrap()],
    );
    let refs1: Vec<&str> = args1.iter().map(String::as_str).collect();
    let out1 = run_no_path(dir.path(), &refs1);
    assert!(
        out1.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&out1.stderr)
    );
    let html2 = dir.path().join("risk2.html");
    let json2 = dir.path().join("risk2.json");
    let args2 = explicit_diff(
        html2.to_str().unwrap(),
        &["--json", json2.to_str().unwrap()],
    );
    let refs2: Vec<&str> = args2.iter().map(String::as_str).collect();
    let out2 = run_no_path(dir.path(), &refs2);
    assert!(out2.status.success());

    let html_text1 = std::fs::read_to_string(&html1).unwrap();
    let html_text2 = std::fs::read_to_string(&html2).unwrap();
    let json_text1 = std::fs::read_to_string(&json1).unwrap();
    let json_text2 = std::fs::read_to_string(&json2).unwrap();
    assert_eq!(html_text1, html_text2);
    assert_eq!(json_text1, json_text2);
    assert!(!json_text1.contains("coverage"), "{json_text1}");
    assert!(html_text1.contains("node-risk"));
    assert!(html_text1.contains("riskLabel"));
    assert!(html_text1.contains("riskDetailText"));
    assert!(html_text1.contains("nodeMetricRows"));
    assert!(html_text1.contains("\"Risk\""));

    let model: Value = serde_json::from_str(&json_text1).unwrap();
    let find = |layer: &str, id: &str| -> &Value {
        model["layers"][layer]["nodes"]
            .as_array()
            .unwrap()
            .iter()
            .find(|n| n["id"] == id)
            .unwrap_or_else(|| panic!("missing node {id} in layer {layer}"))
    };

    let system = find("system", "repo");
    assert_eq!(system["risk"]["production_changes"], 1);
    assert_eq!(system["risk"]["test_changes"], 1);
    assert_eq!(system["risk"]["modifier"], 1.0);
    assert_eq!(system["risk"]["score"], 1.0);

    let core = find("container", "repo:core");
    assert_eq!(core["risk"]["production_changes"], 1);
    assert_eq!(core["risk"]["test_changes"], 0);
    assert_eq!(core["risk"]["score"], 1.0);
    let tests = find("container", "repo:tests");
    assert_eq!(tests["risk"]["production_changes"], 0);
    assert_eq!(tests["risk"]["test_changes"], 1);
    assert_eq!(tests["risk"]["score"], 0.0);

    let production = find("symbol", "repo:core:orders::create_order");
    assert_eq!(production["risk"]["production_changes"], 1);
    assert_eq!(production["risk"]["test_changes"], 0);
    assert_eq!(production["risk"]["score"], 1.0);
    let test_symbol = find("symbol", "repo:tests:test_orders::verify_payment");
    assert_eq!(test_symbol["risk"]["production_changes"], 0);
    assert_eq!(test_symbol["risk"]["test_changes"], 1);
    assert_eq!(test_symbol["risk"]["score"], 0.0);

    for layer in model["layers"].as_object().unwrap().values() {
        for node in layer["nodes"].as_array().unwrap() {
            assert_eq!(
                node["risk"]["modifier"], 1.0,
                "no coverage should keep modifier neutral for {}",
                node["id"]
            );
        }
    }
}

#[test]
fn mixed_metadata_adapter_and_folded_report_provenance() {
    let dir = tempfile::tempdir().unwrap();
    let cpuprofile = r#"{"nodes":[
      {"id":1,"callFrame":{"functionName":"(root)","url":"","lineNumber":-1},"children":[10]},
      {"id":10,"callFrame":{"functionName":"create_order","url":"src/api/orders.py","lineNumber":0},"children":[]}
    ],"samples":[10]}"#;
    std::fs::write(dir.path().join("base.cpuprofile"), cpuprofile).unwrap();
    std::fs::write(dir.path().join("target.folded"), "verify_payment 3\n").unwrap();
    std::fs::write(
        dir.path().join("target.ctags.json"),
        "{\"_type\":\"tag\",\"name\":\"verify_payment\",\"path\":\"src/api/auth.py\",\"line\":1,\"kind\":\"function\"}\n",
    )
    .unwrap();

    let html1 = dir.path().join("mixed1.html");
    let json1 = dir.path().join("mixed1.json");
    let run = |html: &std::path::Path, json: &std::path::Path| {
        let h = html.to_str().unwrap();
        let j = json.to_str().unwrap();
        let out = run_no_path(
            dir.path(),
            &[
                "diff",
                "base.cpuprofile",
                "target.folded",
                "--target-ctags",
                "target.ctags.json",
                "--json",
                j,
                "--html",
                h,
            ],
        );
        assert!(
            out.status.success(),
            "stderr: {}",
            String::from_utf8_lossy(&out.stderr)
        );
    };
    run(&html1, &json1);
    let html2 = dir.path().join("mixed2.html");
    let json2 = dir.path().join("mixed2.json");
    run(&html2, &json2);

    let html_text = std::fs::read_to_string(&html1).unwrap();
    let json_text = std::fs::read_to_string(&json1).unwrap();
    assert_eq!(html_text, std::fs::read_to_string(&html2).unwrap());
    assert_eq!(json_text, std::fs::read_to_string(&json2).unwrap());
    let model: Value = serde_json::from_str(&json_text).unwrap();
    assert_eq!(model["inputs"]["base_format"], "cpuprofile");
    assert_eq!(model["inputs"]["target_format"], "folded");
    assert_eq!(model["inputs"]["base_ctags_used"], false);
    assert_eq!(model["inputs"]["target_ctags_used"], true);
    assert_eq!(model["inputs"]["base_ctags"], "not used (adapter metadata)");
    assert_eq!(model["inputs"]["target_ctags"], "target.ctags.json");
    let symbol_nodes = model["layers"]["symbol"]["nodes"].as_array().unwrap();
    assert!(symbol_nodes
        .iter()
        .any(|n| n["id"] == "repo:core:orders::create_order" && n["change"] == "removed"));
    assert!(symbol_nodes
        .iter()
        .any(|n| n["id"] == "repo:core:auth::verify_payment" && n["change"] == "added"));
    assert!(html_text.contains("C4View.riskLabel"));
    assert!(html_text.contains("resolved symbol index"));
}

#[test]
fn folded_flagless_json_has_no_provenance_fields() {
    let dir = tempfile::tempdir().unwrap();
    write_fixture(dir.path());
    let json_path = dir.path().join("folded.json");
    let html_path = dir.path().join("folded.html");
    let args = explicit_diff(
        html_path.to_str().unwrap(),
        &["--json", json_path.to_str().unwrap()],
    );
    let refs: Vec<&str> = args.iter().map(String::as_str).collect();
    let out = run_no_path(dir.path(), &refs);
    assert!(out.status.success());
    let model: Value = serde_json::from_str(&std::fs::read_to_string(&json_path).unwrap()).unwrap();
    for field in [
        "base_format",
        "target_format",
        "base_ctags_used",
        "target_ctags_used",
    ] {
        assert!(model["inputs"].get(field).is_none(), "unexpected {field}");
    }
}

#[test]
fn metadata_cpuprofile_maps_lcov_without_ctags() {
    let dir = tempfile::tempdir().unwrap();
    let base = r#"{"nodes":[
      {"id":1,"callFrame":{"functionName":"(root)","url":""},"children":[10]},
      {"id":10,"callFrame":{"functionName":"create_order","url":"src/api/orders.py","lineNumber":0},"children":[]}
    ],"samples":[10]}"#;
    let target = r#"{"nodes":[
      {"id":1,"callFrame":{"functionName":"(root)","url":""},"children":[10]},
      {"id":10,"callFrame":{"functionName":"create_order","url":"src/api/orders.py","lineNumber":0},"children":[20]},
      {"id":20,"callFrame":{"functionName":"helper","url":"src/api/orders.py","lineNumber":1},"children":[]}
    ],"samples":[20]}"#;
    std::fs::write(dir.path().join("base.cpuprofile"), base).unwrap();
    std::fs::write(dir.path().join("target.cpuprofile"), target).unwrap();
    std::fs::write(
        dir.path().join("target.info"),
        "SF:src/api/orders.py\nDA:1,1\nDA:2,1\nend_of_record\n",
    )
    .unwrap();

    let json_path = dir.path().join("cov.json");
    let html_path = dir.path().join("cov.html");
    let out = run_no_path(
        dir.path(),
        &[
            "diff",
            "base.cpuprofile",
            "target.cpuprofile",
            "--target-coverage",
            "target.info",
            "--json",
            json_path.to_str().unwrap(),
            "--html",
            html_path.to_str().unwrap(),
        ],
    );
    assert!(
        out.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let model: Value = serde_json::from_str(&std::fs::read_to_string(&json_path).unwrap()).unwrap();
    assert_eq!(model["inputs"]["base_format"], "cpuprofile");
    assert_eq!(model["inputs"]["base_ctags_used"], false);
    assert_eq!(model["inputs"]["target_ctags_used"], false);
    let helper = model["layers"]["symbol"]["nodes"]
        .as_array()
        .unwrap()
        .iter()
        .find(|n| n["id"] == "repo:core:orders::helper")
        .unwrap();
    assert_eq!(helper["coverage_target"]["status"], "covered");
    assert_eq!(helper["coverage_target"]["covered_lines"], 1);
    assert_eq!(helper["coverage_target"]["total_lines"], 1);
}

#[test]
fn speedscope_stdlib_frames_collapse_into_synthetic_symbol() {
    let dir = tempfile::tempdir().unwrap();
    let base = r#"{"shared":{"frames":[{"name":"app::run","file":"src/app.rs","line":1}]},
      "profiles":[{"type":"sampled","unit":"none","samples":[[0]],"weights":[5]}]}"#;
    let target = r#"{"shared":{"frames":[
        {"name":"app::run","file":"src/app.rs","line":1},
        {"name":"std::fs::read","file":"/toolchain/lib/rustlib/src/rust/library/std/src/fs.rs","line":10}
      ]},"profiles":[{"type":"sampled","unit":"none","samples":[[0,1]],"weights":[5]}]}"#;
    std::fs::write(dir.path().join("base.speedscope.json"), base).unwrap();
    std::fs::write(dir.path().join("target.speedscope.json"), target).unwrap();

    let json_path = dir.path().join("stdlib.json");
    let html_path = dir.path().join("stdlib.html");
    let out = run_no_path(
        dir.path(),
        &[
            "diff",
            "base.speedscope.json",
            "target.speedscope.json",
            "--system-name",
            "acme",
            "--json",
            json_path.to_str().unwrap(),
            "--html",
            html_path.to_str().unwrap(),
        ],
    );
    assert!(
        out.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );

    let model: Value = serde_json::from_str(&std::fs::read_to_string(&json_path).unwrap()).unwrap();
    let symbol_nodes = model["layers"]["symbol"]["nodes"].as_array().unwrap();
    let synth_id = "acme:stdlib:rust_std::rust_std";
    let synth = symbol_nodes
        .iter()
        .find(|n| n["id"] == synth_id)
        .expect("synthetic rust_std symbol node");
    assert_eq!(synth["qualified_name"], "rust_std");
    assert_eq!(synth["label"], "rust_std");
    assert_eq!(synth["kind"], "stdlib");
    assert_eq!(synth["file"], "stdlib/rust_std");
    assert_eq!(synth["weight_target"], 5);
    assert!(synth.get("risk").is_none());
    assert_eq!(synth["stdlib"]["key"], "rust_std");
    assert_eq!(synth["stdlib"]["label"], "Rust std");
    let members = synth["stdlib"]["members"].as_array().unwrap();
    assert_eq!(members.len(), 1);
    assert_eq!(members[0]["qualified_name"], "std::fs::read");
    assert_eq!(members[0]["file"], "fs.rs");
    assert_eq!(members[0]["weight_base"], 0);
    assert_eq!(members[0]["weight_target"], 5);

    assert!(!symbol_nodes
        .iter()
        .any(|n| n["id"] == "acme:core:fs::std__fs__read"));
    assert!(!symbol_nodes
        .iter()
        .any(|n| n["qualified_name"] == "std::fs::read"));

    let summary = &model["summary"]["stdlib"];
    assert_eq!(summary["base_members"], 0);
    assert_eq!(summary["target_members"], 1);
    assert_eq!(summary["base_libraries"], 0);
    assert_eq!(summary["target_libraries"], 1);
    assert_eq!(summary["base_collapsed_symbols"], 1);
    assert_eq!(summary["target_collapsed_symbols"], 2);
    assert_eq!(summary["base_collapsed_edges"], 0);
    assert_eq!(summary["target_collapsed_edges"], 1);

    let html = std::fs::read_to_string(&html_path).unwrap();
    assert!(html.contains("Collapsed std symbols"));
    assert!(html.contains("node.stdlib"));
    assert!(html.contains("functions collapse per library"));
    assert!(html.contains("Stdlib: base"));
    assert!(html.contains("\"stdlib\":{\"key\":\"rust_std\""));
}
