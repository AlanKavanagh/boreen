use boreen::adapters::{parse_capture, AdapterInput, Capture};
use boreen::coverage_input::{parse_lcov, CoverageReport};
use boreen::ctags_input::{parse_ctags_json, CtagsTag};
use boreen::layers::LayerContext;
use boreen::profile_diff::{
    build_diagram_model_from_resolved, DiagramModel, DisplayDefaults, InputLabels,
};
use boreen::resolve::{resolve_capture, ResolvedCapture};
use boreen::util::Side;
use std::path::PathBuf;

const COMPONENTS: usize = 20;
const METHODS_PER_COMPONENT: usize = 8;
const STACKS: usize = 1500;
const CPUPROFILE_NODES: usize = 300;
const CPUPROFILE_SAMPLES: usize = 4000;
const PERF_EVENTS: usize = 400;

pub struct WorkloadFixture {
    pub base_folded: String,
    pub target_folded: String,
    pub base_ctags_json: String,
    pub target_ctags_json: String,
    pub base_lcov: String,
    pub target_lcov: String,
    pub cpuprofile_json: Vec<u8>,
    pub perf_script: String,
    pub base_tags: Vec<CtagsTag>,
    pub target_tags: Vec<CtagsTag>,
    pub base_capture: Capture,
    pub target_capture: Capture,
    pub base_resolved: ResolvedCapture,
    pub target_resolved: ResolvedCapture,
    pub base_coverage: CoverageReport,
    pub target_coverage: CoverageReport,
    pub model: DiagramModel,
}

fn folded_stack(index: usize) -> Vec<String> {
    let depth = 1 + index % 6;
    (0..depth)
        .map(|k| {
            let component = (index * 7 + k * 11) % COMPONENTS;
            let method = (index / 20 + k * 3) % METHODS_PER_COMPONENT;
            format!("Service{component:02}::method_{method}")
        })
        .collect()
}

fn novel_stack(index: usize) -> Vec<String> {
    let depth = 2 + index % 4;
    (0..depth)
        .map(|k| {
            let component = (k * 5 + index * 3 + 17) % COMPONENTS;
            let method = (k * 2 + index + 7) % METHODS_PER_COMPONENT;
            format!("Service{component:02}::method_{method}")
        })
        .collect()
}

fn generate_folded(side: Side) -> String {
    let mut out = String::new();
    for index in 0..STACKS {
        let frames = if side == Side::Target && index >= STACKS - 4 {
            novel_stack(index - (STACKS - 4))
        } else {
            folded_stack(index)
        };
        let weight = match side {
            Side::Base => 1 + (index * 13) % 97,
            Side::Target => 1 + ((index * 13 + 7) % 97),
        };
        out.push_str(&frames.join(";"));
        out.push(' ');
        out.push_str(&weight.to_string());
        out.push('\n');
    }
    out
}

fn generate_ctags_json() -> String {
    let mut out = String::new();
    for component_index in 0..COMPONENTS {
        let component = format!("Service{component_index:02}");
        let path =
            format!("services/service-{component_index:02}/src/service_{component_index:02}.py");
        for method_index in 0..METHODS_PER_COMPONENT {
            let line = 1 + method_index * 4;
            out.push_str(&format!(
                "{{\"_type\":\"tag\",\"name\":\"method_{method_index}\",\"path\":\"{path}\",\"line\":{line},\"kind\":\"method\",\"scope\":\"{component}\"}}\n"
            ));
        }
    }
    out
}

fn generate_lcov(side: Side) -> String {
    let mut out = String::new();
    for component_index in 0..COMPONENTS {
        let path =
            format!("services/service-{component_index:02}/src/service_{component_index:02}.py");
        out.push_str(&format!("SF:{path}\n"));
        for method_index in 0..METHODS_PER_COMPONENT {
            let line = 1 + method_index * 4;
            let hits = match side {
                Side::Base => 1 + (component_index + method_index) % 4,
                Side::Target => 1 + (component_index * 3 + method_index) % 5,
            };
            out.push_str(&format!("FN:{line},method_{method_index}\n"));
            out.push_str(&format!("FNDA:{hits},method_{method_index}\n"));
            out.push_str(&format!("DA:{line},{hits}\n"));
            out.push_str(&format!("DA:{},0\n", line + 1));
        }
        out.push_str("end_of_record\n");
    }
    out
}

fn generate_cpuprofile() -> Vec<u8> {
    let mut nodes = Vec::with_capacity(CPUPROFILE_NODES);
    for id in 1..=CPUPROFILE_NODES {
        let component = (id * 7 + id / 5) % COMPONENTS;
        let function_name = if id == 1 {
            "(root)".to_string()
        } else {
            format!(
                "Service{component:02}::method_{}",
                id % METHODS_PER_COMPONENT
            )
        };
        let url = if id == 1 {
            String::new()
        } else {
            format!("services/service-{component:02}/src/service_{component:02}.py")
        };
        let mut children = Vec::new();
        let left = id * 2;
        if left <= CPUPROFILE_NODES {
            children.push(left);
        }
        if left + 1 <= CPUPROFILE_NODES {
            children.push(left + 1);
        }
        let parent = if id == 1 { None } else { Some(id / 2) };
        nodes.push(serde_json::json!({
            "id": id,
            "parent": parent,
            "children": children,
            "callFrame": {
                "functionName": function_name,
                "url": url,
                "lineNumber": id % 30,
            },
        }));
    }
    let samples: Vec<u64> = (0..CPUPROFILE_SAMPLES)
        .map(|i| (2 + (i * 17 + i / 7) % (CPUPROFILE_NODES - 1)) as u64)
        .collect();
    serde_json::to_vec(&serde_json::json!({
        "nodes": nodes,
        "samples": samples,
        "startTime": 0,
        "endTime": 1000,
    }))
    .expect("synthetic cpuprofile serializes")
}

fn generate_perf_script() -> String {
    let mut out = String::new();
    for index in 0..PERF_EVENTS {
        let period = 1 + (index * 37) % 1000;
        out.push_str(&format!(
            "boreen {index} 1000000.{index:06}: {period} cycles:u:\n"
        ));
        let depth = 2 + index % 5;
        for k in 0..depth {
            let component = (index * 5 + k * 7) % COMPONENTS;
            let method = (index + k * 3) % METHODS_PER_COMPONENT;
            out.push_str(&format!(
                "\t    7f{:04x} Service{component:02}::method_{method}+0x{:x} (/opt/boreen/service.so)\n",
                index * 16 + k,
                k * 4
            ));
        }
    }
    out
}

impl WorkloadFixture {
    pub fn new() -> Self {
        let base_folded = generate_folded(Side::Base);
        let target_folded = generate_folded(Side::Target);
        let base_ctags_json = generate_ctags_json();
        let target_ctags_json = generate_ctags_json();
        let base_lcov = generate_lcov(Side::Base);
        let target_lcov = generate_lcov(Side::Target);
        let cpuprofile_json = generate_cpuprofile();
        let perf_script = generate_perf_script();

        let base_tags =
            parse_ctags_json(&base_ctags_json, Side::Base).expect("synthetic base ctags parse");
        let target_tags = parse_ctags_json(&target_ctags_json, Side::Target)
            .expect("synthetic target ctags parse");

        let base_input = AdapterInput {
            bytes: base_folded.clone().into_bytes(),
            path: PathBuf::from("base.folded"),
        };
        let target_input = AdapterInput {
            bytes: target_folded.clone().into_bytes(),
            path: PathBuf::from("target.folded"),
        };
        let base_capture =
            parse_capture(&base_input, None, Side::Base).expect("synthetic base folded parses");
        let target_capture = parse_capture(&target_input, None, Side::Target)
            .expect("synthetic target folded parses");

        let context = LayerContext::default();
        let base_resolved = resolve_capture(base_capture.clone(), &context, None, Some(&base_tags));
        let target_resolved =
            resolve_capture(target_capture.clone(), &context, None, Some(&target_tags));

        let base_coverage =
            parse_lcov(&base_lcov, Side::Base, "base.info").expect("synthetic base lcov parses");
        let target_coverage = parse_lcov(&target_lcov, Side::Target, "target.info")
            .expect("synthetic target lcov parses");

        let labels = InputLabels {
            base_profile: "base.folded".into(),
            target_profile: "target.folded".into(),
            base_ctags: "base.ctags.json".into(),
            target_ctags: "target.ctags.json".into(),
            base_coverage: Some("base.info".into()),
            target_coverage: Some("target.info".into()),
            base_format: Some("folded".into()),
            target_format: Some("folded".into()),
            ..Default::default()
        };
        let model = build_diagram_model_from_resolved(
            &base_resolved.samples,
            &target_resolved.samples,
            &base_resolved.index,
            &target_resolved.index,
            labels,
            DisplayDefaults::default(),
            Some(&base_coverage),
            Some(&target_coverage),
        );

        let fixture = Self {
            base_folded,
            target_folded,
            base_ctags_json,
            target_ctags_json,
            base_lcov,
            target_lcov,
            cpuprofile_json,
            perf_script,
            base_tags,
            target_tags,
            base_capture,
            target_capture,
            base_resolved,
            target_resolved,
            base_coverage,
            target_coverage,
            model,
        };
        assert!(fixture.target_capture.needs_ctags());
        assert!(!fixture.target_tags.is_empty());
        assert!(
            fixture.model.summary.symbol_edges_added > 0
                || fixture.model.summary.symbol_edges_removed > 0
                || fixture.model.summary.symbol_nodes_changed > 0
        );
        fixture
    }

    pub fn base_folded_input(&self) -> AdapterInput {
        AdapterInput {
            bytes: self.base_folded.clone().into_bytes(),
            path: PathBuf::from("base.folded"),
        }
    }

    pub fn target_folded_input(&self) -> AdapterInput {
        AdapterInput {
            bytes: self.target_folded.clone().into_bytes(),
            path: PathBuf::from("target.folded"),
        }
    }

    pub fn cpuprofile_input(&self) -> AdapterInput {
        AdapterInput {
            bytes: self.cpuprofile_json.clone(),
            path: PathBuf::from("synthetic.cpuprofile"),
        }
    }

    pub fn perf_script_input(&self) -> AdapterInput {
        AdapterInput {
            bytes: self.perf_script.clone().into_bytes(),
            path: PathBuf::from("synthetic.perf"),
        }
    }
}
