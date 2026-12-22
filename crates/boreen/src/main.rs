use anyhow::{bail, Context, Result};
use boreen::adapters::{parse_capture, AdapterInput};
use boreen::coverage_input::parse_lcov;
use boreen::ctags_input::parse_ctags_json;
use boreen::diagram::render_diagram_html;
use boreen::profile_diff::{build_diagram_model_from_resolved, DisplayDefaults, InputLabels};
use boreen::resolve::resolve_capture;
use boreen::tool_input::{generate_ctags_text, resolve_layer_context};
use boreen::util::Side;
use clap::{Args, Parser, Subcommand};
use std::io::Write;
use std::path::{Path, PathBuf};

#[derive(Parser, Debug)]
#[command(
    name = "boreen",
    version,
    about = "Compare two profile captures and emit an execution diff report"
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand, Debug)]
enum Command {
    /// Diff two profiles and emit an HTML report and/or JSON model
    Diff(DiffArgs),
}

#[derive(Args, Debug)]
struct DiffArgs {
    /// Base profile capture (folded or adapter format)
    #[arg(value_name = "BASE_PROFILE")]
    base_profile: PathBuf,
    /// Target profile capture (folded or adapter format)
    #[arg(value_name = "TARGET_PROFILE")]
    target_profile: PathBuf,
    /// Base profile adapter id: folded, pprof, cpuprofile, speedscope, perf-script, jfr-json (auto-detected when omitted)
    #[arg(long, value_name = "ID")]
    base_format: Option<String>,
    /// Target profile adapter id: folded, pprof, cpuprofile, speedscope, perf-script, jfr-json (auto-detected when omitted)
    #[arg(long, value_name = "ID")]
    target_format: Option<String>,
    /// Repository root for hierarchy naming and automatic ctags when needed
    #[arg(long, value_name = "PATH")]
    repo: Option<PathBuf>,
    /// Base git revision for automatic ctags when needed (default: working tree)
    #[arg(long, value_name = "REF")]
    base_rev: Option<String>,
    /// Target git revision for automatic ctags when needed (default: working tree)
    #[arg(long, value_name = "REF")]
    target_rev: Option<String>,
    /// Optional Universal Ctags JSON for the base side (enrichment or name-only resolution)
    #[arg(long, value_name = "FILE")]
    base_ctags: Option<PathBuf>,
    /// Optional Universal Ctags JSON for the target side (enrichment or name-only resolution)
    #[arg(long, value_name = "FILE")]
    target_ctags: Option<PathBuf>,
    /// Explicit ctags binary for automatic Universal Ctags generation when needed
    #[arg(long, value_name = "PATH")]
    ctags_bin: Option<PathBuf>,
    /// Write HTML report to this path (use - for stdout)
    #[arg(long, value_name = "FILE")]
    html: Option<PathBuf>,
    /// Write JSON diagram model to this path (use - for stdout)
    #[arg(long, value_name = "FILE")]
    json: Option<PathBuf>,
    /// Override the single system name (default: repo directory basename)
    #[arg(long, value_name = "NAME")]
    system_name: Option<String>,
    /// Free-form base capture provenance note shown in the report
    #[arg(long, value_name = "TEXT")]
    base_capture: Option<String>,
    /// Free-form target capture provenance note shown in the report
    #[arg(long, value_name = "TEXT")]
    target_capture: Option<String>,
    /// Base LCOV coverage tracefile (.info) for the base side
    #[arg(long, value_name = "FILE")]
    base_coverage: Option<PathBuf>,
    /// Target LCOV coverage tracefile (.info) for the target side
    #[arg(long, value_name = "FILE")]
    target_coverage: Option<PathBuf>,
    /// Default the HTML report to hiding test/benchmark files (default)
    #[arg(long, conflicts_with = "show_tests")]
    hide_tests: bool,
    /// Include test/benchmark symbols in the default report view
    #[arg(long, conflicts_with = "hide_tests")]
    show_tests: bool,
    /// Materiality threshold as percent of total samples (default 1.0; 0 disables)
    #[arg(long, default_value_t = 1.0, value_name = "PERCENT")]
    min_share: f64,
}

fn read_text(path: &Path, side: Side, kind: &str) -> Result<String> {
    std::fs::read_to_string(path)
        .with_context(|| format!("failed to read {side} {kind} '{}'", path.display()))
}

fn read_bytes(path: &Path, side: Side, kind: &str) -> Result<Vec<u8>> {
    std::fs::read(path)
        .with_context(|| format!("failed to read {side} {kind} '{}'", path.display()))
}

fn display_path(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

fn load_or_generate_ctags(
    side: Side,
    explicit: Option<&Path>,
    repo: Option<&Path>,
    rev: Option<&str>,
    ctags_bin: Option<&Path>,
) -> Result<(String, String)> {
    if let Some(path) = explicit {
        let text = read_text(path, side, "ctags")?;
        return Ok((text, display_path(path)));
    }
    let Some(repo) = repo else {
        bail!(
            "no {side} ctags file supplied; pass --{side}-ctags or --repo for automatic ctags generation"
        );
    };
    let text = generate_ctags_text(repo, rev, ctags_bin).with_context(|| {
        format!(
            "failed to auto-generate {side} ctags for repo '{}'{}",
            repo.display(),
            rev.map(|r| format!(" at rev '{r}'")).unwrap_or_default()
        )
    })?;
    let label = format!(
        "auto:{}@{}",
        display_path(repo),
        rev.filter(|r| !r.trim().is_empty()).unwrap_or("WORK")
    );
    Ok((text, label))
}

fn write_output(path: &Path, content: &str) -> Result<()> {
    if path.as_os_str() == "-" {
        print!("{content}");
        std::io::stdout().flush()?;
        return Ok(());
    }
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)
                .with_context(|| format!("failed to create {}", parent.display()))?;
        }
    }
    std::fs::write(path, content).with_context(|| format!("failed to write {}", path.display()))?;
    Ok(())
}

fn run_diff(args: DiffArgs) -> Result<()> {
    if !args.min_share.is_finite() || args.min_share < 0.0 {
        bail!("--min-share must be a non-negative finite percent");
    }
    let context = resolve_layer_context(args.repo.as_deref(), args.system_name.as_deref());

    let base_capture = parse_capture(
        &AdapterInput {
            bytes: read_bytes(&args.base_profile, Side::Base, "profile")?,
            path: args.base_profile.clone(),
        },
        args.base_format.as_deref(),
        Side::Base,
    )
    .with_context(|| {
        format!(
            "failed to parse base profile '{}'",
            args.base_profile.display()
        )
    })?;
    let target_capture = parse_capture(
        &AdapterInput {
            bytes: read_bytes(&args.target_profile, Side::Target, "profile")?,
            path: args.target_profile.clone(),
        },
        args.target_format.as_deref(),
        Side::Target,
    )
    .with_context(|| {
        format!(
            "failed to parse target profile '{}'",
            args.target_profile.display()
        )
    })?;
    let base_format_id = base_capture.format.to_string();
    let target_format_id = target_capture.format.to_string();
    let use_provenance = base_format_id != "folded"
        || target_format_id != "folded"
        || args.base_format.is_some()
        || args.target_format.is_some();

    let load_side_ctags = |side: Side,
                           explicit: Option<&Path>,
                           needs_ctags: bool,
                           repo: Option<&Path>,
                           rev: Option<&str>,
                           ctags_bin: Option<&Path>|
     -> Result<Option<(Vec<boreen::ctags_input::CtagsTag>, String)>> {
        if !needs_ctags {
            return Ok(None);
        }
        let repo_auto = repo.or_else(|| {
            if explicit.is_none() {
                Some(Path::new("."))
            } else {
                None
            }
        });
        let (text, label) = load_or_generate_ctags(side, explicit, repo_auto, rev, ctags_bin)
            .with_context(|| {
                format!("{side} profile requires ctags to resolve frames without file or scope metadata")
            })?;
        let tags = parse_ctags_json(&text, side)
            .with_context(|| format!("failed to parse {side} ctags '{label}'"))?;
        Ok(Some((tags, label)))
    };
    let base_ctags = load_side_ctags(
        Side::Base,
        args.base_ctags.as_deref(),
        args.base_ctags.is_some() || base_format_id == "folded" || base_capture.needs_ctags(),
        args.repo.as_deref(),
        args.base_rev.as_deref(),
        args.ctags_bin.as_deref(),
    )?;
    let target_ctags = load_side_ctags(
        Side::Target,
        args.target_ctags.as_deref(),
        args.target_ctags.is_some() || target_format_id == "folded" || target_capture.needs_ctags(),
        args.repo.as_deref(),
        args.target_rev.as_deref(),
        args.ctags_bin.as_deref(),
    )?;

    let base_tags = base_ctags.as_ref().map(|(tags, _)| tags.as_slice());
    let target_tags = target_ctags.as_ref().map(|(tags, _)| tags.as_slice());
    let base_resolved = resolve_capture(base_capture, &context, args.repo.as_deref(), base_tags);
    let target_resolved =
        resolve_capture(target_capture, &context, args.repo.as_deref(), target_tags);
    let base_ctags_label = base_ctags
        .as_ref()
        .map(|(_, label)| label.clone())
        .unwrap_or_else(|| "not used (adapter metadata)".to_string());
    let target_ctags_label = target_ctags
        .as_ref()
        .map(|(_, label)| label.clone())
        .unwrap_or_else(|| "not used (adapter metadata)".to_string());

    let base_coverage = match args.base_coverage.as_deref() {
        Some(path) => {
            let text = read_text(path, Side::Base, "coverage")?;
            Some(parse_lcov(&text, Side::Base, &display_path(path))?)
        }
        None => None,
    };
    let target_coverage = match args.target_coverage.as_deref() {
        Some(path) => {
            let text = read_text(path, Side::Target, "coverage")?;
            Some(parse_lcov(&text, Side::Target, &display_path(path))?)
        }
        None => None,
    };

    let inputs = InputLabels {
        base_profile: display_path(&args.base_profile),
        target_profile: display_path(&args.target_profile),
        base_ctags: base_ctags_label,
        target_ctags: target_ctags_label,
        base_capture: args.base_capture.clone(),
        target_capture: args.target_capture.clone(),
        base_coverage: args.base_coverage.as_deref().map(display_path),
        target_coverage: args.target_coverage.as_deref().map(display_path),
        base_format: use_provenance.then(|| base_format_id.clone()),
        target_format: use_provenance.then(|| target_format_id.clone()),
        base_ctags_used: use_provenance.then_some(base_resolved.ctags_used),
        target_ctags_used: use_provenance.then_some(target_resolved.ctags_used),
    };
    let hide_tests = if args.show_tests {
        false
    } else if args.hide_tests {
        true
    } else {
        DisplayDefaults::default().hide_tests
    };
    let defaults = DisplayDefaults {
        hide_tests,
        materiality_pct: args.min_share,
    };

    let model = build_diagram_model_from_resolved(
        &base_resolved.samples,
        &target_resolved.samples,
        &base_resolved.index,
        &target_resolved.index,
        inputs,
        defaults,
        base_coverage.as_ref(),
        target_coverage.as_ref(),
    );

    let mut html_path = args.html;
    let json_path = args.json;
    if html_path.is_none() && json_path.is_none() {
        html_path = Some(PathBuf::from("boreen-diff.html"));
    }
    let html_stdout = html_path
        .as_deref()
        .map(|p| p.as_os_str() == "-")
        .unwrap_or(false);
    let json_stdout = json_path
        .as_deref()
        .map(|p| p.as_os_str() == "-")
        .unwrap_or(false);
    if html_stdout && json_stdout {
        bail!("--html and --json cannot both write to stdout");
    }

    if let Some(path) = &json_path {
        let mut json = serde_json::to_string_pretty(&model)?;
        json.push('\n');
        write_output(path, &json)?;
    }
    if let Some(path) = &html_path {
        let html = render_diagram_html(&model)?;
        write_output(path, &html)?;
    }
    Ok(())
}

fn main() {
    let cli = Cli::parse();
    let result = match cli.command {
        Command::Diff(args) => run_diff(args),
    };
    if let Err(err) = result {
        eprintln!("boreen: error: {err:#}");
        std::process::exit(1);
    }
}
