use flate2::read::GzDecoder;
use flate2::write::GzEncoder;
use flate2::Compression;
use serde_json::Value;
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::Command;

#[path = "support/pprof_fixture.rs"]
mod pprof_fixture;

const FORBIDDEN_PATH_FRAGMENTS: [&str; 5] =
    ["/Users/", "/home/", "/private/var/", "C:\\", "file:///"];

fn bin() -> &'static str {
    env!("CARGO_BIN_EXE_boreen")
}

fn workspace_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .to_path_buf()
}

fn run_example(args: &[&str]) -> (Value, String) {
    let dir = tempfile::tempdir().unwrap();
    let json_path = dir.path().join("model.json");
    let html_path = dir.path().join("report.html");
    let output = Command::new(bin())
        .current_dir(workspace_root())
        .env("PATH", "")
        .arg("diff")
        .args(args)
        .arg("--json")
        .arg(&json_path)
        .arg("--html")
        .arg(&html_path)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let model: Value = serde_json::from_str(&fs::read_to_string(&json_path).unwrap()).unwrap();
    let html = fs::read_to_string(&html_path).unwrap();
    (model, html)
}

fn node_view(model: &Value, layer: &str, hide_tests: bool) -> Value {
    let dir = tempfile::tempdir().unwrap();
    let model_path = dir.path().join("model.json");
    fs::write(&model_path, serde_json::to_string(model).unwrap()).unwrap();
    let script = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/examples_view.js");
    let output = Command::new("node")
        .arg(&script)
        .arg(&model_path)
        .arg(layer)
        .arg(if hide_tests { "true" } else { "false" })
        .current_dir(workspace_root())
        .output()
        .unwrap_or_else(|err| panic!("node is required for the examples view test: {err}"));
    assert!(
        output.status.success(),
        "node examples view failed\nstderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    serde_json::from_slice(&output.stdout).unwrap()
}

fn folded_args() -> Vec<&'static str> {
    vec![
        "examples/folded-ctags/base.folded",
        "examples/folded-ctags/target.folded",
        "--base-ctags",
        "examples/folded-ctags/base.ctags.json",
        "--target-ctags",
        "examples/folded-ctags/target.ctags.json",
        "--base-coverage",
        "examples/folded-ctags/base.info",
        "--target-coverage",
        "examples/folded-ctags/target.info",
        "--system-name",
        "acme",
    ]
}

fn speedscope_args() -> Vec<&'static str> {
    vec![
        "examples/speedscope/base.speedscope.json",
        "examples/speedscope/target.speedscope.json",
        "--system-name",
        "acme",
    ]
}

fn pprof_args() -> Vec<&'static str> {
    vec![
        "examples/pprof/base.pprof",
        "examples/pprof/target.pprof",
        "--base-coverage",
        "examples/pprof/base.info",
        "--target-coverage",
        "examples/pprof/target.info",
        "--system-name",
        "acme",
    ]
}

fn jfr_args() -> Vec<&'static str> {
    vec![
        "examples/jfr-json/base.jfr.json",
        "examples/jfr-json/target.jfr.json",
        "--system-name",
        "acme",
    ]
}

fn assert_metadata_adapter(model: &Value, format: &str) {
    assert_eq!(model["inputs"]["base_format"], format);
    assert_eq!(model["inputs"]["target_format"], format);
    assert_eq!(model["inputs"]["base_ctags_used"], false);
    assert_eq!(model["inputs"]["target_ctags_used"], false);
    assert_eq!(model["inputs"]["base_ctags"], "not used (adapter metadata)");
    assert_eq!(
        model["inputs"]["target_ctags"],
        "not used (adapter metadata)"
    );
}

#[test]
fn folded_ctags_example_shows_expected_signals() {
    let args = folded_args();
    let (model, _) = run_example(&args);
    assert_eq!(
        model["inputs"]["base_ctags"],
        "examples/folded-ctags/base.ctags.json"
    );
    assert_eq!(
        model["inputs"]["target_ctags"],
        "examples/folded-ctags/target.ctags.json"
    );
    for field in [
        "base_format",
        "target_format",
        "base_ctags_used",
        "target_ctags_used",
    ] {
        assert!(model["inputs"].get(field).is_none(), "unexpected {field}");
    }
    assert_eq!(model["summary"]["base_samples"], 975);
    assert_eq!(model["summary"]["target_samples"], 1488);
    assert_eq!(model["defaults"]["hide_tests"], true);

    let symbol = &model["layers"]["symbol"];
    let nodes = symbol["nodes"].as_array().unwrap();
    let added_edges = symbol["edges_added"].as_array().unwrap();
    let material = added_edges
        .iter()
        .find(|e| {
            e["from"] == "acme:orders-service:OrderService::OrderService__create_order"
                && e["to"]
                    == "acme:inventory-service:InventoryService::InventoryService__reserve_stock"
        })
        .expect("material added edge");
    assert_eq!(material["weight_target"], 600);
    assert_eq!(model["summary"]["symbol_nodes_added"], 1);
    assert_eq!(model["summary"]["symbol_nodes_changed"], 2);
    assert_eq!(model["summary"]["symbol_edges_added"], 1);
    assert_eq!(model["summary"]["symbol_edges_removed"], 0);
    let ignored = &model["summary"]["ignored"];
    assert_eq!(ignored["symbol_nodes_added"], 1);
    assert_eq!(ignored["symbol_nodes_changed"], 1);
    assert_eq!(ignored["symbol_edges_added"], 3);
    assert_eq!(ignored["symbol_edges_removed"], 0);
    assert!(
        !nodes
            .iter()
            .any(|n| n["id"].as_str().unwrap().contains("save_order")),
        "edge-preserving weight shift must not be a delta node"
    );
    assert!(
        !nodes
            .iter()
            .any(|n| n["id"].as_str().unwrap().contains("send_receipt")),
        "low-support notification symbol is ignored"
    );
    assert!(added_edges.iter().all(|e| {
        !e["from"].as_str().unwrap().contains("send_receipt")
            && !e["to"].as_str().unwrap().contains("send_receipt")
    }));
    let create = nodes
        .iter()
        .find(|n| n["id"] == "acme:orders-service:OrderService::OrderService__create_order")
        .expect("create_order delta node");
    assert_eq!(create["coverage_target"]["status"], "partial");
    assert_eq!(create["coverage_target"]["covered_lines"], 2);
    assert_eq!(create["coverage_target"]["total_lines"], 4);
    assert_eq!(create["risk"]["modifier"], 1.25);

    let test = nodes
        .iter()
        .find(|n| n["id"] == "acme:tests:test_orders::test_create_order")
        .expect("test delta node");
    assert_eq!(test["is_test"], true);

    let view = node_view(&model, "symbol", true);
    assert_eq!(view["hidden"]["count"], 1);
    assert!(view["residualNodes"].as_array().unwrap().is_empty());
    assert!(!view["nodeIds"]
        .as_array()
        .unwrap()
        .iter()
        .any(|id| id.as_str().unwrap().contains("test_create_order")));
    let shown_view = node_view(&model, "symbol", false);
    assert!(shown_view["nodeIds"]
        .as_array()
        .unwrap()
        .iter()
        .any(|id| id.as_str().unwrap().contains("test_create_order")));
    let component = node_view(&model, "component", true);
    assert!(component["residualNodes"].as_array().unwrap().is_empty());

    let mut shown_args = args.clone();
    shown_args.push("--show-tests");
    let (shown, _) = run_example(&shown_args);
    assert_eq!(shown["defaults"]["hide_tests"], false);
}

#[test]
fn speedscope_example_shows_expected_signals() {
    let (model, _) = run_example(&speedscope_args());
    assert_metadata_adapter(&model, "speedscope");
    assert_eq!(model["summary"]["base_samples"], 8_500_000);
    assert_eq!(model["summary"]["target_samples"], 11_000_000);

    let symbol = &model["layers"]["symbol"];
    let added = symbol["edges_added"].as_array().unwrap();
    let edge = added
        .iter()
        .find(|e| {
            e["from"] == "acme:orders-service:orders::create_order"
                && e["to"] == "acme:inventory-service:inventory::reserve_stock"
        })
        .expect("added speedscope edge");
    assert_eq!(edge["weight_target"], 7_500_000);
    assert!(!symbol["nodes"]
        .as_array()
        .unwrap()
        .iter()
        .any(|n| n["id"].as_str().unwrap().contains("charge_card")));
    let delta_edges = symbol["edges_added"]
        .as_array()
        .unwrap()
        .iter()
        .chain(symbol["edges_removed"].as_array().unwrap().iter());
    assert!(!delta_edges.into_iter().any(|e| {
        e["from"].as_str().unwrap().contains("charge_card")
            || e["to"].as_str().unwrap().contains("charge_card")
    }));
}

#[test]
fn pprof_example_shows_expected_signals() {
    assert_eq!(
        pprof_fixture::base_bytes(),
        fs::read(workspace_root().join("examples/pprof/base.pprof")).unwrap()
    );
    assert_eq!(
        pprof_fixture::target_bytes(),
        fs::read(workspace_root().join("examples/pprof/target.pprof")).unwrap()
    );

    let (model, _) = run_example(&pprof_args());
    assert_metadata_adapter(&model, "pprof");
    assert_eq!(model["summary"]["base_samples"], 780);
    assert_eq!(model["summary"]["target_samples"], 960);

    let symbol = &model["layers"]["symbol"];
    let edge = symbol["edges_added"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["to"].as_str().unwrap().contains("reserve_stock"))
        .expect("pprof added edge");
    assert_eq!(edge["weight_target"], 700);

    let nodes = symbol["nodes"].as_array().unwrap();
    let create = nodes
        .iter()
        .find(|n| n["id"] == "acme:orders-service:OrderService::OrderService.create_order")
        .expect("pprof create_order node");
    assert_eq!(create["coverage_target"]["status"], "partial");
    assert_eq!(create["coverage_target"]["covered_lines"], 2);
    assert_eq!(create["coverage_target"]["total_lines"], 4);
    assert_eq!(create["risk"]["modifier"], 1.25);
    assert!(nodes.iter().all(|n| {
        let file = n["file"].as_str().unwrap_or("");
        !file.is_empty() && !file.starts_with('/') && !file.starts_with("C:\\")
    }));
}

#[test]
fn jfr_json_example_shows_expected_signals() {
    let (model, _) = run_example(&jfr_args());
    assert_metadata_adapter(&model, "jfr-json");
    assert_eq!(model["summary"]["base_samples"], 8);
    assert_eq!(model["summary"]["target_samples"], 10);

    let symbol = &model["layers"]["symbol"];
    let edge = symbol["edges_added"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| {
            e["from"] == "acme:core:OrderService::com.acme.OrderService__createOrder"
                && e["to"] == "acme:core:InventoryService::com.acme.InventoryService__reserveStock"
        })
        .expect("jfr added edge");
    assert_eq!(edge["weight_target"], 7);

    let nodes = symbol["nodes"].as_array().unwrap();
    let create = nodes
        .iter()
        .find(|n| n["id"] == "acme:core:OrderService::com.acme.OrderService__createOrder")
        .expect("jfr createOrder node");
    assert_eq!(create["container"], "core");
    assert_eq!(create["component"], "OrderService");
    assert_eq!(
        create["qualified_name"],
        "com.acme.OrderService::createOrder"
    );
    assert!(!nodes
        .iter()
        .any(|n| n["id"].as_str().unwrap().contains("chargeCard")));
    let delta_edges = symbol["edges_added"]
        .as_array()
        .unwrap()
        .iter()
        .chain(symbol["edges_removed"].as_array().unwrap().iter());
    assert!(!delta_edges.into_iter().any(|e| {
        e["from"].as_str().unwrap().contains("chargeCard")
            || e["to"].as_str().unwrap().contains("chargeCard")
    }));
}

#[test]
fn examples_are_deterministic() {
    for args in [folded_args(), speedscope_args(), pprof_args(), jfr_args()] {
        let (model1, html1) = run_example(&args);
        let (model2, html2) = run_example(&args);
        assert_eq!(model1, model2);
        assert_eq!(html1, html2);
    }
}

fn check_corpus(root: &Path) -> Result<(), String> {
    let mut paths = Vec::new();
    collect_files(root, &mut paths)?;
    paths.sort();
    for path in paths {
        let relative = path.strip_prefix(root).unwrap().display().to_string();
        let metadata = fs::metadata(&path).map_err(|e| format!("{relative}: {e}"))?;
        if metadata.len() > 64 * 1024 {
            return Err(format!("{relative}: file exceeds 64 KiB"));
        }
        let name = path.file_name().unwrap().to_string_lossy();
        let extension = path
            .extension()
            .map(|e| e.to_string_lossy().to_ascii_lowercase())
            .unwrap_or_default();
        if name == "model.json"
            || matches!(
                extension.as_str(),
                "html"
                    | "profraw"
                    | "profdata"
                    | "wasm"
                    | "o"
                    | "a"
                    | "so"
                    | "dylib"
                    | "exe"
                    | "dll"
            )
        {
            return Err(format!(
                "{relative}: disallowed generated or binary artifact"
            ));
        }
        if extension == "pprof" {
            let raw = fs::read(&path).map_err(|e| format!("{relative}: {e}"))?;
            let mut decoder = GzDecoder::new(raw.as_slice());
            let mut decoded = Vec::new();
            decoder
                .read_to_end(&mut decoded)
                .map_err(|e| format!("{relative}: invalid gzip: {e}"))?;
            check_text(&String::from_utf8_lossy(&decoded), &relative)?;
            continue;
        }
        let raw = fs::read(&path).map_err(|e| format!("{relative}: {e}"))?;
        let text = std::str::from_utf8(&raw)
            .map_err(|_| format!("{relative}: binary file is not allowed outside .pprof"))?;
        check_text(text, &relative)?;
    }
    Ok(())
}

fn collect_files(dir: &Path, out: &mut Vec<PathBuf>) -> Result<(), String> {
    let entries = fs::read_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    for entry in entries {
        let path = entry.map_err(|e| format!("{}: {e}", dir.display()))?.path();
        if path.is_dir() {
            collect_files(&path, out)?;
        } else {
            out.push(path);
        }
    }
    Ok(())
}

fn check_text(text: &str, relative: &str) -> Result<(), String> {
    for fragment in FORBIDDEN_PATH_FRAGMENTS {
        if text.contains(fragment) {
            return Err(format!(
                "{relative}: contains forbidden path fragment {fragment}"
            ));
        }
    }
    Ok(())
}

#[test]
fn corpus_is_public_and_small() {
    check_corpus(&workspace_root().join("examples")).unwrap();
}

#[test]
fn corpus_check_rejects_unsafe_inputs() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(
        dir.path().join("bad.md"),
        "source: /Users/alice/private/repo\n",
    )
    .unwrap();
    let err = check_corpus(dir.path()).unwrap_err();
    assert!(err.contains("forbidden path"), "{err}");

    let dir = tempfile::tempdir().unwrap();
    let mut encoder = GzEncoder::new(Vec::new(), Compression::default());
    encoder.write_all(b"prof/home/alice/private/repo").unwrap();
    let compressed = encoder.finish().unwrap();
    fs::write(dir.path().join("bad.pprof"), compressed).unwrap();
    let err = check_corpus(dir.path()).unwrap_err();
    assert!(err.contains("forbidden path"), "{err}");

    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("report.html"), "<html></html>").unwrap();
    let err = check_corpus(dir.path()).unwrap_err();
    assert!(err.contains("disallowed"), "{err}");
}
