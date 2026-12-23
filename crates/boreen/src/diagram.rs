use crate::profile_diff::DiagramModel;
use crate::util::escape_json_for_script;
use anyhow::Result;
use std::sync::OnceLock;

const TEMPLATE: &str = include_str!("diagram/template.html");
const STYLE: &str = include_str!("diagram/style.css");
const LOGO_JPG: &[u8] = include_bytes!("diagram/boreen-logo-64.jpg");
const COMMON_JS: &str = include_str!("diagram/common.js");
const TEXT_JS: &str = include_str!("diagram/text.js");
const METRICS_JS: &str = include_str!("diagram/metrics.js");
const CONFIDENCE_JS: &str = include_str!("diagram/confidence.js");
const PARTITION_JS: &str = include_str!("diagram/partition.js");
const LAYOUT_JS: &str = include_str!("diagram/layout.js");
const VIEWPORT_JS: &str = include_str!("diagram/viewport.js");
const PANELS_JS: &str = include_str!("diagram/panels.js");
const GRAPH_JS: &str = include_str!("diagram/graph.js");
const APP_JS: &str = include_str!("diagram/app.js");

fn wrap_module(source: &str) -> String {
    format!("(function () {{\n{source}\n}})();")
}

fn script_source() -> &'static str {
    static SCRIPT: OnceLock<String> = OnceLock::new();
    SCRIPT.get_or_init(|| {
        let mut out = String::new();
        out.push_str("(function () {\n");
        for wrapped in [
            wrap_module(COMMON_JS),
            wrap_module(TEXT_JS),
            wrap_module(METRICS_JS),
            wrap_module(CONFIDENCE_JS),
            wrap_module(PARTITION_JS),
            wrap_module(LAYOUT_JS),
            wrap_module(VIEWPORT_JS),
        ] {
            out.push_str(&wrapped);
            out.push('\n');
        }
        for raw in [PANELS_JS, GRAPH_JS, APP_JS] {
            out.push_str(raw);
            out.push('\n');
        }
        out.push_str("})();");
        out
    })
}

/// Render the complete self-contained interactive diagram HTML document.
pub fn render_diagram_html(model: &DiagramModel) -> Result<String> {
    let model_json = serde_json::to_string(model)?;
    let safe_json = escape_json_for_script(&model_json);
    let empty_hidden = if model.applicable_layers.is_empty() {
        ""
    } else {
        " hidden"
    };
    let script = script_source();
    let logo_data_uri = format!("data:image/jpeg;base64,{}", base64_encode(LOGO_JPG));
    Ok(fill_template(
        TEMPLATE,
        &[
            ("__STYLE__", STYLE),
            ("__VERSION__", env!("CARGO_PKG_VERSION")),
            ("__LOGO_DATA_URI__", logo_data_uri.as_str()),
            ("__EMPTY_HIDDEN__", empty_hidden),
            ("__MODEL_JSON__", &safe_json),
            ("__SCRIPT__", &script),
        ],
    ))
}

fn base64_encode(bytes: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b0 = u32::from(chunk[0]);
        let b1 = chunk.get(1).map_or(0, |&b| u32::from(b));
        let b2 = chunk.get(2).map_or(0, |&b| u32::from(b));
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((n >> 18) & 0x3f) as usize] as char);
        out.push(TABLE[((n >> 12) & 0x3f) as usize] as char);
        out.push(if chunk.len() > 1 {
            TABLE[((n >> 6) & 0x3f) as usize] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            TABLE[(n & 0x3f) as usize] as char
        } else {
            '='
        });
    }
    out
}

fn fill_template(template: &str, parts: &[(&str, &str)]) -> String {
    let mut out = String::with_capacity(template.len());
    let mut rest = template;
    while let Some(idx) = rest.find("__") {
        out.push_str(&rest[..idx]);
        let after = &rest[idx..];
        match parts.iter().find(|(token, _)| after.starts_with(token)) {
            Some((token, value)) => {
                out.push_str(value);
                rest = &after[token.len()..];
            }
            None => {
                out.push_str("__");
                rest = &after[2..];
            }
        }
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::coverage_input::parse_lcov;
    use crate::ctags_input::CtagsTag;
    use crate::layers::{Layer, SymbolIndex};
    use crate::profile_diff::{
        build_diagram_model, build_diagram_model_with_coverage, DisplayDefaults, InputLabels,
    };
    use crate::profile_input::StackSample;
    use crate::util::Side;

    fn tag(name: &str, path: &str) -> CtagsTag {
        CtagsTag {
            name: name.into(),
            path: path.into(),
            line: Some(7),
            kind: Some("function".into()),
            scope: None,
            signature: None,
        }
    }

    fn sample_model() -> DiagramModel {
        let idx = SymbolIndex::from_tags(&[tag("create_order", "src/api/orders/orders.py")]);
        build_diagram_model(
            &[StackSample {
                frames: vec!["create_order".into()],
                weight: 1,
            }],
            &[
                StackSample {
                    frames: vec!["create_order".into()],
                    weight: 3,
                },
                StackSample {
                    frames: vec!["unused".into()],
                    weight: 1,
                },
            ],
            &idx,
            &idx,
            InputLabels {
                base_profile: "base.folded".into(),
                target_profile: "target.folded".into(),
                base_ctags: "base.json".into(),
                target_ctags: "target.json".into(),
                ..Default::default()
            },
        )
    }

    #[test]
    fn embeds_model_and_has_interactive_hooks() {
        let html = render_diagram_html(&sample_model()).unwrap();
        assert!(html.starts_with("<!DOCTYPE html>"));
        assert!(html.contains("id=\"boreen-profile-diff\""));
        assert!(html.contains("id=\"graph\""));
        assert!(html.contains("id=\"details\""));
        assert!(html.contains("id=\"files\""));
        assert!(html.contains("id=\"files-list\""));
        assert!(html.contains("id=\"brief\""));
        assert!(html.contains("id=\"triage\""));
        assert!(html.contains("id=\"btn-toggle-files\""));
        assert!(html.contains("id=\"btn-toggle-brief\""));
        assert!(html.contains("id=\"btn-toggle-triage\""));
        assert!(html.contains("id=\"file-chip\""));
        assert!(html.contains("id=\"btn-toggle-details\""));
        assert!(html.contains("id=\"btn-toggle-review\""));
        assert!(html.contains("id=\"review-rail\""));
        assert!(html.contains("id=\"graph-col\""));
        assert!(html.contains("id=\"identity-card\""));
        assert!(html.contains("role=\"tooltip\""));
        assert!(!html.contains("id=\"graph-legend\""));
        assert!(html.contains("id=\"filters-summary\""));
        assert!(html.contains("id=\"sample-chip\""));
        assert!(html.contains("data-version=\""));
        assert!(!html.contains("__VERSION__"));
        assert!(html.contains("id=\"find-input\""));
        assert!(html.contains("aria-label=\"Zoom in\""));
        assert!(html.contains("* { box-sizing: border-box; }"));
        assert!(html.contains("id=\"chk-hide-tests\""));
        assert!(html.contains("id=\"min-share\""));
        assert!(html.contains("Drill down to"));
        assert!(!html.contains("__MODEL_JSON__"));
        assert!(!html.contains("__EMPTY_HIDDEN__"));
        assert!(!html.contains("<script src="));
        assert!(!html.contains("<link "));
    }

    #[test]
    fn empty_model_is_hidden_attribute_free_and_valid() {
        let idx = SymbolIndex::default();
        let model = build_diagram_model(
            &[],
            &[],
            &idx,
            &idx,
            InputLabels {
                base_profile: "b".into(),
                target_profile: "t".into(),
                base_ctags: "bc".into(),
                target_ctags: "tc".into(),
                ..Default::default()
            },
        );
        let html = render_diagram_html(&model).unwrap();
        assert!(html.contains(
            "id=\"empty-state\"><span id=\"empty-state-text\">No profile-observed changes."
        ));
        assert!(html.contains("\"applicable_layers\":[]"));
    }

    #[test]
    fn escapes_script_breaking_content_and_is_deterministic() {
        let idx = SymbolIndex::from_tags(&[tag(
            "</script><script>alert(1)</script>",
            "src/api/orders/xss.py",
        )]);
        let model = build_diagram_model(
            &[],
            &[StackSample {
                frames: vec!["</script><script>alert(1)</script>".into()],
                weight: 1,
            }],
            &idx,
            &idx,
            InputLabels {
                base_profile: "b</script>".into(),
                target_profile: "t".into(),
                base_ctags: "bc".into(),
                target_ctags: "tc".into(),
                ..Default::default()
            },
        );
        let a = render_diagram_html(&model).unwrap();
        let b = render_diagram_html(&model).unwrap();
        assert_eq!(a, b);
        assert!(!a.contains("</script><script>alert(1)"));
        assert!(a.contains("\\u003c/script\\u003e"));
        assert!(a.contains("\\u003cscript\\u003ealert(1)"));
    }

    fn coverage_model() -> DiagramModel {
        let idx = SymbolIndex::from_tags(&[
            tag("create_order", "src/api/orders/orders.py"),
            tag("verify", "src/api/auth/auth.py"),
        ]);
        let base_report = parse_lcov(
            "SF:src/api/orders/orders.py\nDA:8,1\nend_of_record\n",
            Side::Base,
            "base.info",
        )
        .unwrap();
        let target_report = parse_lcov(
            "SF:src/api/orders/orders.py\nDA:8,1\nend_of_record\nSF:src/api/auth/auth.py\nDA:8,0\nend_of_record\n",
            Side::Target,
            "target.info",
        )
        .unwrap();
        build_diagram_model_with_coverage(
            &[StackSample {
                frames: vec!["create_order".into()],
                weight: 1,
            }],
            &[
                StackSample {
                    frames: vec!["create_order".into()],
                    weight: 1,
                },
                StackSample {
                    frames: vec!["create_order".into(), "verify".into()],
                    weight: 2,
                },
            ],
            &idx,
            &idx,
            InputLabels {
                base_profile: "base.folded".into(),
                target_profile: "target.folded".into(),
                base_ctags: "base.json".into(),
                target_ctags: "target.json".into(),
                base_coverage: Some("base.info".into()),
                target_coverage: Some("target.info".into()),
                ..Default::default()
            },
            DisplayDefaults::default(),
            Some(&base_report),
            Some(&target_report),
        )
    }

    fn embedded_model_text(html: &str) -> &str {
        let marker = "id=\"boreen-profile-diff\">";
        let start = html.find(marker).expect("model marker") + marker.len();
        let end = html[start..].find("</script>").expect("model end") + start;
        &html[start..end]
    }

    #[test]
    fn without_coverage_no_coverage_model_fields_and_filter_stays_hidden() {
        let html = render_diagram_html(&sample_model()).unwrap();
        let embedded = embedded_model_text(&html);
        assert!(!embedded.contains("coverage"), "{embedded}");
        assert!(html.contains("id=\"coverage-filter\" hidden"));
        assert!(html.contains("covFilter.hidden = !hasCoverage();"));
    }

    #[test]
    fn with_coverage_embeds_fields_and_coverage_render_hooks() {
        let model = coverage_model();
        let html = render_diagram_html(&model).unwrap();
        let html_again = render_diagram_html(&model).unwrap();
        assert_eq!(html, html_again);
        let embedded = embedded_model_text(&html);
        assert!(embedded.contains("\"coverage\":"), "{embedded}");
        assert!(embedded.contains("\"coverage_target\":"), "{embedded}");
        assert!(embedded.contains("\"coverage_base\":"), "{embedded}");
        assert!(
            embedded.contains("\"base_coverage\":\"base.info\""),
            "{embedded}"
        );
        assert!(
            embedded.contains("\"target_coverage\":\"target.info\""),
            "{embedded}"
        );
        assert!(
            embedded.contains("\"from_status\":\"covered\""),
            "{embedded}"
        );
        assert!(
            embedded.contains("\"to_status\":\"uncovered\""),
            "{embedded}"
        );
        assert!(embedded.contains("\"risk\":"), "{embedded}");
        assert!(embedded.contains("\"production_changes\""), "{embedded}");
        assert!(embedded.contains("\"test_changes\""), "{embedded}");
        assert!(embedded.contains("\"modifier\""), "{embedded}");

        assert!(html.contains("id=\"chk-uncovered\""));
        assert!(html.contains("Uncovered/partial only"));
        assert!(html.contains("coverage-pill"));
        assert!(html.contains("data-coverage-status"));
        assert!(html.contains("data-status"));
        assert!(html.contains("Coverage summary"));
        assert!(html.contains("coverage covered"));
        assert!(html.contains("coverage partial"));
        assert!(html.contains("coverage uncovered"));
        assert!(html.contains("coverage unknown"));
        assert!(html.contains("Base coverage"));
        assert!(html.contains("Target coverage"));
        assert!(html.contains("appendCoverageBriefLine"));
        assert!(html.contains("passesCoverageFilter"));
        assert!(html.contains("edgeCoverageStatus"));
        assert!(html.contains("coverageDetail"));
        assert!(html.contains("edgeCoverageText"));
        assert!(html.contains("edgeCoverageMarker"));
        assert!(html.contains("edge-coverage"));
        assert!(html.contains("edgeMetricRows"));
        assert!(html.contains("nodeMetricRows"));
        assert!(html.contains("syncPanelToggles"));
        assert!(html.contains("edge-link"));
        assert!(html.contains("node-risk"));
        assert!(html.contains("riskLabel"));
        assert!(html.contains("riskDetailText"));
        assert!(html.contains("\"Risk\""));
    }

    #[test]
    fn risk_fields_render_without_coverage_and_keep_coverage_keys_absent() {
        let idx = SymbolIndex::from_tags(&[
            tag("create_order", "src/api/orders.py"),
            tag("test_orders", "tests/test_orders.py"),
        ]);
        let model = build_diagram_model(
            &[],
            &[StackSample {
                frames: vec!["create_order".into(), "test_orders".into()],
                weight: 3,
            }],
            &idx,
            &idx,
            InputLabels {
                base_profile: "b".into(),
                target_profile: "t".into(),
                base_ctags: "bc".into(),
                target_ctags: "tc".into(),
                ..Default::default()
            },
        );
        let html = render_diagram_html(&model).unwrap();
        let html_again = render_diagram_html(&model).unwrap();
        assert_eq!(html, html_again);
        let embedded = embedded_model_text(&html);
        assert!(embedded.contains("\"risk\":"), "{embedded}");
        assert!(embedded.contains("\"modifier\":1.0"), "{embedded}");
        assert!(!embedded.contains("coverage"), "{embedded}");
        assert!(html.contains("node-risk"));
        assert!(html.contains("C4View.riskLabel"));
        assert!(html.contains("C4View.riskDetailText"));
        assert!(html.contains("nodeMetricRows"));
        assert!(html.contains("riskDetailText"));
        assert!(html.contains("\"Risk\""));
    }

    #[test]
    fn model_json_contains_all_layers_defaults_and_normalized_totals() {
        let model = sample_model();
        assert!(model.applicable_layers.is_empty());
        assert_eq!(model.layers.len(), 4);
        assert!(model.layers.contains_key(&Layer::Symbol));
        assert_eq!(model.defaults.materiality_pct, 1.0);
        assert_eq!(model.summary.base_samples, 1);
        assert_eq!(model.summary.target_samples, 4);
        let json = serde_json::to_string(&model).unwrap();
        assert!(json.contains("\"system\""));
        assert!(json.contains("\"symbol\""));
        assert!(json.contains("\"base_samples\":1"));
        assert!(json.contains("\"target_samples\":4"));
    }

    #[test]
    fn adapter_provenance_fields_render_format_and_ctags_rows() {
        let mut model = coverage_model();
        model.inputs.base_format = Some("pprof".to_string());
        model.inputs.target_format = Some("folded".to_string());
        model.inputs.base_ctags_used = Some(false);
        model.inputs.target_ctags_used = Some(true);
        model.inputs.base_ctags = "not used (adapter metadata)".to_string();
        let html = render_diagram_html(&model).unwrap();
        let html_again = render_diagram_html(&model).unwrap();
        assert_eq!(html, html_again);
        let embedded = embedded_model_text(&html);
        assert!(embedded.contains("\"base_format\":\"pprof\""), "{embedded}");
        assert!(
            embedded.contains("\"target_format\":\"folded\""),
            "{embedded}"
        );
        assert!(embedded.contains("\"base_ctags_used\":false"), "{embedded}");
        assert!(
            embedded.contains("\"target_ctags_used\":true"),
            "{embedded}"
        );
        assert!(html.contains("addKv(meta, \"Base format\""));
        assert!(html.contains("addKv(meta, \"Base ctags used\""));
        assert!(html.contains("resolved symbol index"));
        assert!(html.contains("ctags used:"));
    }

    #[test]
    fn report_shell_hooks_labels_card_and_pure_helpers_are_embedded() {
        let html = render_diagram_html(&sample_model()).unwrap();
        assert!(html.contains("min-width: 1100px"));
        assert!(html.contains("max-width: 1099px"));
        assert!(html.contains("BREAKPOINT_PX = 1100"));
        assert!(html.contains("id=\"details\""));
        assert!(!html.contains("id=\"provenance\""));
        assert!(html.contains("overview-metadata"));
        assert!(html.contains("Provenance & metadata"));
        assert!(html.contains("node-label"));
        assert!(html.contains("ui-monospace, SFMono-Regular, Menlo, Consolas, monospace"));
        assert!(html.contains("C4.truncateMiddle"));
        assert!(html.contains("C4.fitLabel"));
        assert!(html.contains("C4.placeCard"));
        assert!(html.contains("C4.countWeightsAvailable"));
        assert!(html.contains("C4.weightUnit"));
        assert!(html.contains("C4.edgeWeightLabel"));
        assert!(html.contains("C4.edgeCoverageText"));
        assert!(html.contains("C4.nodeMetricRows"));
        assert!(html.contains("C4.edgeMetricRows"));
        assert!(html.contains("C4.shareDeltaInterval"));
        assert!(html.contains("C4.samplingApplicability"));
        assert!(html.contains("C4.intervalText"));
        assert!(html.contains("C4.defaultFilterState"));
        assert!(html.contains("C4.hiddenTestSummary"));
        assert!(html.contains("C4.filteredSymbolNodes"));
        assert!(html.contains("C4.readerLabel"));
        assert!(html.contains("C4.readerLabels"));
        assert!(html.contains("C4.nodePrimaryText"));
        assert!(html.contains("C4.hiddenLedger"));
        assert!(html.contains("C4.ledgerEntryText"));
        assert!(html.contains("C4.nodeKindEnabled"));
        assert!(html.contains("C4.edgeKindEnabled"));
        assert!(html.contains("C4.nodeFileKey"));
        assert!(html.contains("Show only these files"));
        assert!(html.contains("Clear file filter"));
        assert!(html.contains("file-filter"));
        assert!(html.contains("Show tests"));
        assert!(html.contains("Show all changes"));
        assert!(html.contains("hidden-ledger"));
        assert!(html.contains("id=\"chk-node-added\""));
        assert!(html.contains("id=\"chk-node-changed\""));
        assert!(html.contains("id=\"chk-node-removed\""));
        assert!(html.contains("id=\"chk-edge-added\""));
        assert!(html.contains("id=\"chk-edge-removed\""));
        assert!(html.contains("the report Min share filter cannot restore them"));
        assert!(html.contains("role=\"tooltip\""));
        assert!(html.contains("pointer-events: none"));
        assert!(html.contains("max-height: calc(100% - 16px)"));
        assert!(html.contains("tabindex: 0"));
        assert!(html.contains("stopPropagation"));
        assert!(html.contains("hideIdentityCard"));
        assert!(html.contains("within sampling noise"));
        assert!(html.contains("sampling interval not applicable"));
        assert!(html.contains("sampling interval unavailable"));
        assert!(html.contains("correlated stack autocorrelation"));
        assert!(html.contains("not run-to-run stability"));
        assert!(!html.contains("svgEl(\"title\")"));
        assert!(!html.contains("createElementNS(SVG_NS, \"title\")"));
    }

    #[test]
    fn header_embeds_logo_and_github_link() {
        let html = render_diagram_html(&sample_model()).unwrap();
        assert!(html.contains("class=\"brand-logo\""));
        assert!(html.contains("src=\"data:image/jpeg;base64,/9j/"));
        assert!(!html.contains("__LOGO_DATA_URI__"));
        assert!(html.contains("href=\"https://github.com/AlanKavanagh/boreen\""));
        assert!(html.contains("aria-label=\"Boreen on GitHub\""));
        assert!(html.contains(".brand-logo { width: 28px; height: 28px; flex: none; border-radius: 6px; display: block; }"));
        assert!(html.contains(".repo-link { display: inline-flex;"));
        assert!(html.contains(".repo-link svg { width: 18px; height: 18px; fill: currentColor; }"));
        assert!(html.contains(".repo-link:hover { background: #f1f5f9; color: #0f172a; }"));
        assert!(html.contains(", .repo-link:focus-visible { outline: 2px solid #2563eb;"));
    }

    #[test]
    fn base64_encoder_matches_standard_padding() {
        assert_eq!(base64_encode(b""), "");
        assert_eq!(base64_encode(b"f"), "Zg==");
        assert_eq!(base64_encode(b"fo"), "Zm8=");
        assert_eq!(base64_encode(b"foo"), "Zm9v");
        assert_eq!(base64_encode(b"foobar"), "Zm9vYmFy");
    }

    #[test]
    fn embedded_assets_include_view_logic_and_controls() {
        let html = render_diagram_html(&sample_model()).unwrap();
        assert!(html.contains("id=\"btn-fit\""));
        assert!(html.contains("Fit view"));
        assert!(html.contains("C4.autoView"));
        assert!(html.contains("renderEmptyState"));
        assert!(html.contains("C4.partitionLayer"));
        assert!(html.contains("C4.computeLayout"));
        assert!(html.contains("C4.fitView"));
        assert!(html.contains("C4.zoomToTarget"));
        assert!(html.contains("C4.selectLabelledEdges"));
        assert!(html.contains("residualNodes"));
        assert!(html.contains("promotedEdges"));
        assert!(html.contains("clearPromotions"));
        assert!(html.contains("C4.mapPointer"));
        assert!(html.contains("renderResidualDetails"));
        assert!(html.contains("selectItemInLayer"));
        assert!(html.contains("suppressedNodeCount"));
        assert!(html.contains("\"use strict\""));
        assert!(!html.contains("<script src="));
        assert!(!html.contains("<link "));
    }
}
