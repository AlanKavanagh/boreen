mod support;

use boreen::adapters::{parse_capture, AdapterInput};
use boreen::coverage_input::parse_lcov;
use boreen::ctags_input::parse_ctags_json;
use boreen::diagram::render_diagram_html;
use boreen::layers::LayerContext;
use boreen::profile_diff::{build_diagram_model_from_resolved, DisplayDefaults, InputLabels};
use boreen::resolve::resolve_capture;
use boreen::util::Side;
use criterion::{criterion_group, criterion_main, BatchSize, Criterion};
use std::hint::black_box;
use std::path::PathBuf;
use support::WorkloadFixture;

fn bench_parse(c: &mut Criterion) {
    let fixture = WorkloadFixture::new();
    let inputs = [
        ("synthetic_folded", fixture.base_folded_input()),
        ("synthetic_cpuprofile", fixture.cpuprofile_input()),
        ("synthetic_perf_script", fixture.perf_script_input()),
        (
            "fixture_pprof",
            AdapterInput {
                bytes: include_bytes!("../../../examples/pprof/base.pprof").to_vec(),
                path: PathBuf::from("base.pprof"),
            },
        ),
        (
            "fixture_speedscope",
            AdapterInput {
                bytes: include_bytes!("../../../examples/speedscope/base.speedscope.json").to_vec(),
                path: PathBuf::from("base.speedscope.json"),
            },
        ),
        (
            "fixture_jfr_json",
            AdapterInput {
                bytes: include_str!("../../../examples/jfr-json/base.jfr.json")
                    .as_bytes()
                    .to_vec(),
                path: PathBuf::from("base.jfr.json"),
            },
        ),
    ];

    let mut group = c.benchmark_group("parse");
    for (name, input) in &inputs {
        group.bench_function(*name, |b| {
            b.iter(|| {
                black_box(parse_capture(black_box(input), None, Side::Base).expect("fixture parse"))
            })
        });
    }
    group.finish();
}

fn bench_inputs(c: &mut Criterion) {
    let fixture = WorkloadFixture::new();

    let mut group = c.benchmark_group("inputs");
    group.bench_function("ctags_json", |b| {
        b.iter(|| {
            black_box(
                parse_ctags_json(black_box(&fixture.base_ctags_json), Side::Base)
                    .expect("ctags parse"),
            )
        })
    });
    group.bench_function("lcov", |b| {
        b.iter(|| {
            black_box(
                parse_lcov(black_box(&fixture.base_lcov), Side::Base, "base.info")
                    .expect("lcov parse"),
            )
        })
    });
    group.finish();
}

fn bench_resolve(c: &mut Criterion) {
    let fixture = WorkloadFixture::new();
    let context = LayerContext::default();

    let mut group = c.benchmark_group("resolve");
    group.bench_function("resolve_capture", |b| {
        b.iter_batched(
            || fixture.base_capture.clone(),
            |capture| {
                black_box(resolve_capture(
                    capture,
                    &context,
                    None,
                    Some(&fixture.base_tags),
                ))
            },
            BatchSize::SmallInput,
        )
    });
    group.finish();
}

fn bench_model(c: &mut Criterion) {
    let fixture = WorkloadFixture::new();

    let mut group = c.benchmark_group("model");
    group.bench_function("build_diagram_model_from_resolved", |b| {
        b.iter_batched(
            || (fixture.model.inputs.clone(), DisplayDefaults::default()),
            |(labels, defaults)| {
                black_box(build_diagram_model_from_resolved(
                    &fixture.base_resolved.samples,
                    &fixture.target_resolved.samples,
                    &fixture.base_resolved.index,
                    &fixture.target_resolved.index,
                    labels,
                    defaults,
                    Some(&fixture.base_coverage),
                    Some(&fixture.target_coverage),
                ))
            },
            BatchSize::SmallInput,
        )
    });
    group.finish();
}

fn bench_render(c: &mut Criterion) {
    let fixture = WorkloadFixture::new();

    let mut group = c.benchmark_group("render");
    group.bench_function("render_diagram_html", |b| {
        b.iter(|| {
            black_box(render_diagram_html(black_box(&fixture.model)).expect("render diagram"))
        })
    });
    group.finish();
}

struct PipelineInputs {
    base_input: AdapterInput,
    target_input: AdapterInput,
    base_ctags: String,
    target_ctags: String,
    base_lcov: String,
    target_lcov: String,
    labels: InputLabels,
}

fn bench_pipeline(c: &mut Criterion) {
    let fixture = WorkloadFixture::new();
    let context = LayerContext::default();

    let mut group = c.benchmark_group("pipeline");
    group.bench_function("full", |b| {
        b.iter_batched(
            || PipelineInputs {
                base_input: fixture.base_folded_input(),
                target_input: fixture.target_folded_input(),
                base_ctags: fixture.base_ctags_json.clone(),
                target_ctags: fixture.target_ctags_json.clone(),
                base_lcov: fixture.base_lcov.clone(),
                target_lcov: fixture.target_lcov.clone(),
                labels: fixture.model.inputs.clone(),
            },
            |inputs| {
                let base_capture = parse_capture(&inputs.base_input, None, Side::Base)
                    .expect("base capture parse");
                let target_capture = parse_capture(&inputs.target_input, None, Side::Target)
                    .expect("target capture parse");
                let base_tags =
                    parse_ctags_json(&inputs.base_ctags, Side::Base).expect("base ctags parse");
                let target_tags = parse_ctags_json(&inputs.target_ctags, Side::Target)
                    .expect("target ctags parse");
                let base_resolved = resolve_capture(base_capture, &context, None, Some(&base_tags));
                let target_resolved =
                    resolve_capture(target_capture, &context, None, Some(&target_tags));
                let base_coverage = parse_lcov(&inputs.base_lcov, Side::Base, "base.info")
                    .expect("base lcov parse");
                let target_coverage = parse_lcov(&inputs.target_lcov, Side::Target, "target.info")
                    .expect("target lcov parse");
                let model = build_diagram_model_from_resolved(
                    &base_resolved.samples,
                    &target_resolved.samples,
                    &base_resolved.index,
                    &target_resolved.index,
                    inputs.labels,
                    DisplayDefaults::default(),
                    Some(&base_coverage),
                    Some(&target_coverage),
                );
                black_box(render_diagram_html(&model).expect("render diagram"))
            },
            BatchSize::SmallInput,
        )
    });
    group.finish();
}

criterion_group!(
    benches,
    bench_parse,
    bench_inputs,
    bench_resolve,
    bench_model,
    bench_render,
    bench_pipeline
);
criterion_main!(benches);
