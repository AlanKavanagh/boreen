use crate::adapters::{parse_capture, AdapterInput};
use crate::coverage_input::parse_lcov;
use crate::ctags_input::parse_ctags_json;
use crate::profile_diff::{
    build_diagram_model_from_resolved, DiagramModel, DisplayDefaults, InputLabels,
};
use crate::resolve::resolve_capture;
use crate::tool_input::{generate_ctags_text, resolve_layer_context};
use crate::util::Side;
use anyhow::{bail, Context, Result};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
pub struct DiffRequest {
    pub base_profile: PathBuf,
    pub target_profile: PathBuf,
    pub base_format: Option<String>,
    pub target_format: Option<String>,
    pub repo: Option<PathBuf>,
    pub base_rev: Option<String>,
    pub target_rev: Option<String>,
    pub base_ctags: Option<PathBuf>,
    pub target_ctags: Option<PathBuf>,
    pub ctags_bin: Option<PathBuf>,
    pub system_name: Option<String>,
    pub base_capture: Option<String>,
    pub target_capture: Option<String>,
    pub base_coverage: Option<PathBuf>,
    pub target_coverage: Option<PathBuf>,
    pub hide_tests: bool,
    pub min_share: f64,
}

impl Default for DiffRequest {
    fn default() -> Self {
        Self {
            base_profile: PathBuf::new(),
            target_profile: PathBuf::new(),
            base_format: None,
            target_format: None,
            repo: None,
            base_rev: None,
            target_rev: None,
            base_ctags: None,
            target_ctags: None,
            ctags_bin: None,
            system_name: None,
            base_capture: None,
            target_capture: None,
            base_coverage: None,
            target_coverage: None,
            hide_tests: DisplayDefaults::default().hide_tests,
            min_share: 1.0,
        }
    }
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

fn ctags_label(path: &Path, rev: Option<&str>) -> String {
    format!(
        "auto:{}@{}",
        display_path(path),
        rev.filter(|r| !r.trim().is_empty()).unwrap_or("WORK")
    )
}

fn normalized_rev(rev: Option<&str>) -> Option<&str> {
    rev.map(str::trim)
        .filter(|r| !r.is_empty() && !r.eq_ignore_ascii_case("WORK"))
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
    let label = ctags_label(repo, rev);
    Ok((text, label))
}

pub fn build_diff_model(request: &DiffRequest) -> Result<DiagramModel> {
    if !request.min_share.is_finite() || request.min_share < 0.0 {
        bail!("--min-share must be a non-negative finite percent");
    }
    let context = resolve_layer_context(request.repo.as_deref(), request.system_name.as_deref());

    let base_capture = parse_capture(
        &AdapterInput {
            bytes: read_bytes(&request.base_profile, Side::Base, "profile")?,
            path: request.base_profile.clone(),
        },
        request.base_format.as_deref(),
        Side::Base,
    )
    .with_context(|| {
        format!(
            "failed to parse base profile '{}'",
            request.base_profile.display()
        )
    })?;
    let target_capture = parse_capture(
        &AdapterInput {
            bytes: read_bytes(&request.target_profile, Side::Target, "profile")?,
            path: request.target_profile.clone(),
        },
        request.target_format.as_deref(),
        Side::Target,
    )
    .with_context(|| {
        format!(
            "failed to parse target profile '{}'",
            request.target_profile.display()
        )
    })?;
    let base_format_id = base_capture.format.to_string();
    let target_format_id = target_capture.format.to_string();
    let use_provenance = base_format_id != "folded"
        || target_format_id != "folded"
        || request.base_format.is_some()
        || request.target_format.is_some();

    let load_side_ctags = |side: Side,
                           explicit: Option<&Path>,
                           needs_ctags: bool,
                           repo: Option<&Path>,
                           rev: Option<&str>,
                           ctags_bin: Option<&Path>|
     -> Result<Option<(Vec<crate::ctags_input::CtagsTag>, String)>> {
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
    let base_needs_ctags =
        request.base_ctags.is_some() || base_format_id == "folded" || base_capture.needs_ctags();
    let target_needs_ctags = request.target_ctags.is_some()
        || target_format_id == "folded"
        || target_capture.needs_ctags();
    let auto_repo = |explicit: Option<&Path>| -> Option<&Path> {
        request.repo.as_deref().or_else(|| {
            if explicit.is_none() {
                Some(Path::new("."))
            } else {
                None
            }
        })
    };
    let base_auto_repo = auto_repo(request.base_ctags.as_deref());
    let target_auto_repo = auto_repo(request.target_ctags.as_deref());
    let shared_source = (base_needs_ctags
        && target_needs_ctags
        && request.base_ctags.is_none()
        && request.target_ctags.is_none()
        && base_auto_repo == target_auto_repo
        && normalized_rev(request.base_rev.as_deref())
            == normalized_rev(request.target_rev.as_deref()))
    .then_some(base_auto_repo)
    .flatten();

    let mut base_ctags = None;
    let mut target_ctags = None;
    let mut shared_ctags = None;
    if let Some(repo) = shared_source {
        let (text, _) = load_or_generate_ctags(
            Side::Base,
            None,
            Some(repo),
            request.base_rev.as_deref(),
            request.ctags_bin.as_deref(),
        )
        .with_context(|| {
            "profiles require ctags to resolve frames without file or scope metadata".to_string()
        })?;
        let label = ctags_label(repo, request.base_rev.as_deref());
        let tags = parse_ctags_json(&text, Side::Base)
            .with_context(|| format!("failed to parse base ctags '{label}'"))?;
        shared_ctags = Some(tags);
    } else {
        base_ctags = load_side_ctags(
            Side::Base,
            request.base_ctags.as_deref(),
            base_needs_ctags,
            request.repo.as_deref(),
            request.base_rev.as_deref(),
            request.ctags_bin.as_deref(),
        )?;
        target_ctags = load_side_ctags(
            Side::Target,
            request.target_ctags.as_deref(),
            target_needs_ctags,
            request.repo.as_deref(),
            request.target_rev.as_deref(),
            request.ctags_bin.as_deref(),
        )?;
    }

    let base_tags = base_ctags
        .as_ref()
        .map(|(tags, _)| tags.as_slice())
        .or_else(|| shared_ctags.as_deref());
    let target_tags = target_ctags
        .as_ref()
        .map(|(tags, _)| tags.as_slice())
        .or_else(|| shared_ctags.as_deref());
    let base_resolved = resolve_capture(base_capture, &context, request.repo.as_deref(), base_tags);
    let target_resolved = resolve_capture(
        target_capture,
        &context,
        request.repo.as_deref(),
        target_tags,
    );
    let base_ctags_label = if let Some((_, label)) = &base_ctags {
        label.clone()
    } else if let Some(repo) = shared_source {
        ctags_label(repo, request.base_rev.as_deref())
    } else {
        "not used (adapter metadata)".to_string()
    };
    let target_ctags_label = if let Some((_, label)) = &target_ctags {
        label.clone()
    } else if let Some(repo) = shared_source {
        ctags_label(repo, request.target_rev.as_deref())
    } else {
        "not used (adapter metadata)".to_string()
    };

    let base_coverage = match request.base_coverage.as_deref() {
        Some(path) => {
            let text = read_text(path, Side::Base, "coverage")?;
            Some(parse_lcov(&text, Side::Base, &display_path(path))?)
        }
        None => None,
    };
    let target_coverage = match request.target_coverage.as_deref() {
        Some(path) => {
            let text = read_text(path, Side::Target, "coverage")?;
            Some(parse_lcov(&text, Side::Target, &display_path(path))?)
        }
        None => None,
    };

    let inputs = InputLabels {
        base_profile: display_path(&request.base_profile),
        target_profile: display_path(&request.target_profile),
        base_ctags: base_ctags_label,
        target_ctags: target_ctags_label,
        base_capture: request.base_capture.clone(),
        target_capture: request.target_capture.clone(),
        base_coverage: request.base_coverage.as_deref().map(display_path),
        target_coverage: request.target_coverage.as_deref().map(display_path),
        base_format: use_provenance.then(|| base_format_id.clone()),
        target_format: use_provenance.then(|| target_format_id.clone()),
        base_ctags_used: use_provenance.then_some(base_resolved.ctags_used),
        target_ctags_used: use_provenance.then_some(target_resolved.ctags_used),
    };
    let defaults = DisplayDefaults {
        hide_tests: request.hide_tests,
        materiality_pct: request.min_share,
    };

    Ok(build_diagram_model_from_resolved(
        &base_resolved.samples,
        &target_resolved.samples,
        &base_resolved.index,
        &target_resolved.index,
        inputs,
        defaults,
        base_coverage.as_ref(),
        target_coverage.as_ref(),
    ))
}
