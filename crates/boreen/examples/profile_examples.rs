use anyhow::{bail, Context, Result};
use boreen::adapters::{parse_capture, AdapterInput};
use boreen::diagram::render_diagram_html;
use boreen::pipeline::{build_diff_model, DiffRequest};
use boreen::util::Side;
use flate2::write::GzEncoder;
use flate2::Compression;
use pprof::protos::Message;
use pprof::ProfilerGuardBuilder;
use std::hint::black_box;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::Instant;

// Fixed iterations keep main and PR captures executing the same workload.
const ITERATIONS: usize = 2000;
// Below this the capture is too noisy to pair with another single run.
const MIN_SAMPLES: u64 = 500;
const FREQUENCY_HZ: i32 = 1000;
const CRATE_FRAME_MARKER: &str = "crates/boreen/src/";

fn workload() -> Vec<DiffRequest> {
    vec![
        DiffRequest {
            base_profile: PathBuf::from("examples/folded-ctags/base.folded"),
            target_profile: PathBuf::from("examples/folded-ctags/target.folded"),
            base_ctags: Some(PathBuf::from("examples/folded-ctags/base.ctags.json")),
            target_ctags: Some(PathBuf::from("examples/folded-ctags/target.ctags.json")),
            base_coverage: Some(PathBuf::from("examples/folded-ctags/base.info")),
            target_coverage: Some(PathBuf::from("examples/folded-ctags/target.info")),
            system_name: Some("acme".to_string()),
            ..DiffRequest::default()
        },
        DiffRequest {
            base_profile: PathBuf::from("examples/speedscope/base.speedscope.json"),
            target_profile: PathBuf::from("examples/speedscope/target.speedscope.json"),
            system_name: Some("acme".to_string()),
            ..DiffRequest::default()
        },
        DiffRequest {
            base_profile: PathBuf::from("examples/pprof/base.pprof"),
            target_profile: PathBuf::from("examples/pprof/target.pprof"),
            base_coverage: Some(PathBuf::from("examples/pprof/base.info")),
            target_coverage: Some(PathBuf::from("examples/pprof/target.info")),
            system_name: Some("acme".to_string()),
            ..DiffRequest::default()
        },
        DiffRequest {
            base_profile: PathBuf::from("examples/jfr-json/base.jfr.json"),
            target_profile: PathBuf::from("examples/jfr-json/target.jfr.json"),
            system_name: Some("acme".to_string()),
            ..DiffRequest::default()
        },
    ]
}

struct CaptureStats {
    samples: u64,
    has_crate_frame: bool,
}

fn inspect_capture(bytes: &[u8], path: &Path) -> Result<CaptureStats> {
    let capture = parse_capture(
        &AdapterInput {
            bytes: bytes.to_vec(),
            path: path.to_path_buf(),
        },
        Some("pprof"),
        Side::Target,
    )?;
    let samples = capture.samples.iter().map(|sample| sample.weight).sum();
    let has_crate_frame = capture
        .samples
        .iter()
        .flat_map(|sample| sample.frames.iter())
        .filter_map(|frame| frame.file.as_deref())
        .any(|file| file.contains(CRATE_FRAME_MARKER));
    Ok(CaptureStats {
        samples,
        has_crate_frame,
    })
}

fn gzip(bytes: &[u8]) -> Result<Vec<u8>> {
    let mut encoder = GzEncoder::new(Vec::new(), Compression::default());
    encoder.write_all(bytes)?;
    Ok(encoder.finish()?)
}

fn capture(output: &Path) -> Result<(u64, f64)> {
    let workloads = workload();
    let guard = ProfilerGuardBuilder::default()
        .frequency(FREQUENCY_HZ)
        .blocklist(&["libc", "libgcc", "pthread", "vdso"])
        .build()
        .context("failed to start pprof signal profiler")?;

    let started = Instant::now();
    for _ in 0..ITERATIONS {
        for request in &workloads {
            let model = build_diff_model(request)?;
            let html = render_diagram_html(&model)?;
            black_box(html);
        }
    }
    let elapsed = started.elapsed();

    let report = guard
        .report()
        .build()
        .context("failed to build pprof report")?;
    let profile = report.pprof().context("failed to encode pprof report")?;
    let bytes = gzip(&profile.encode_to_vec())?;
    let stats = inspect_capture(&bytes, output)?;
    if stats.samples < MIN_SAMPLES {
        bail!(
            "captured {} samples over {ITERATIONS} iterations; need at least {MIN_SAMPLES}",
            stats.samples
        );
    }
    if !stats.has_crate_frame {
        bail!("captured profile has no frames from {CRATE_FRAME_MARKER}");
    }
    if let Some(parent) = output.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)
                .with_context(|| format!("failed to create {}", parent.display()))?;
        }
    }
    std::fs::write(output, &bytes)
        .with_context(|| format!("failed to write {}", output.display()))?;
    Ok((stats.samples, elapsed.as_secs_f64()))
}

fn run() -> Result<()> {
    let output = std::env::args_os()
        .nth(1)
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("profile.pprof"));
    if output.exists() {
        std::fs::remove_file(&output)
            .with_context(|| format!("failed to remove existing {}", output.display()))?;
    }
    let (samples, seconds) = capture(&output)?;
    println!(
        "captured {samples} samples over {ITERATIONS} iterations in {seconds:.2}s -> {}",
        output.display()
    );
    Ok(())
}

fn main() {
    if let Err(err) = run() {
        eprintln!("profile_examples: error: {err:#}");
        std::process::exit(1);
    }
}
