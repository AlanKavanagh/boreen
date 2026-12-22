use anyhow::{bail, Context, Result};
use boreen::diagram::render_diagram_html;
use boreen::pipeline::{build_diff_model, DiffRequest};
use boreen::profile_diff::DisplayDefaults;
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
    let DiffArgs {
        base_profile,
        target_profile,
        base_format,
        target_format,
        repo,
        base_rev,
        target_rev,
        base_ctags,
        target_ctags,
        ctags_bin,
        html,
        json,
        system_name,
        base_capture,
        target_capture,
        base_coverage,
        target_coverage,
        hide_tests,
        show_tests,
        min_share,
    } = args;
    let hide_tests = if show_tests {
        false
    } else if hide_tests {
        true
    } else {
        DisplayDefaults::default().hide_tests
    };
    let request = DiffRequest {
        base_profile,
        target_profile,
        base_format,
        target_format,
        repo,
        base_rev,
        target_rev,
        base_ctags,
        target_ctags,
        ctags_bin,
        system_name,
        base_capture,
        target_capture,
        base_coverage,
        target_coverage,
        hide_tests,
        min_share,
    };
    let model = build_diff_model(&request)?;

    let mut html_path = html;
    let json_path = json;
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
