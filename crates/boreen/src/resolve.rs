use crate::adapters::{Capture, Frame};
use crate::ctags_input::CtagsTag;
use crate::layers::{
    derive_symbol_with_context, is_test_symbol, C4Symbol, LayerContext, SymbolIndex,
};
use crate::profile_input::ResolvedSample;
use crate::stdlib::{classify_frame, classify_parts, StdlibLibrary};
use crate::util::{clean_adapter_file, sanitize_segment};
use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::path::Path;

#[derive(Debug, Clone)]
pub struct ResolvedCapture {
    pub format: String,
    pub samples: Vec<ResolvedSample>,
    pub index: SymbolIndex,
    pub ctags_used: bool,
}

type FrameKey = (
    String,
    Option<String>,
    Option<String>,
    Option<String>,
    Option<StdlibLibrary>,
);

fn relativize_file(file: &str, repo_abs: Option<&Path>) -> Option<String> {
    let cleaned = clean_adapter_file(file)?;
    let normalized = cleaned.replace('\\', "/");
    if normalized.starts_with('/') {
        if let Some(repo_abs) = repo_abs {
            if let Ok(rest) = Path::new(&normalized).strip_prefix(repo_abs) {
                let rest = rest.to_string_lossy().replace('\\', "/");
                if !rest.is_empty() {
                    return Some(rest);
                }
            }
            let repo_norm = repo_abs.to_string_lossy().replace('\\', "/");
            let repo_trim = repo_norm.trim_end_matches('/');
            if let Some(rest) = normalized.strip_prefix(&format!("{repo_trim}/")) {
                return Some(rest.to_string());
            }
        }
        return normalized
            .rsplit('/')
            .next()
            .filter(|name| !name.is_empty())
            .map(str::to_string);
    }
    let relative = normalized.strip_prefix("./").unwrap_or(&normalized);
    if relative.is_empty() {
        None
    } else {
        Some(relative.to_string())
    }
}

fn normalize_frames(capture: &mut Capture, repo: Option<&Path>) {
    let repo_abs =
        repo.map(|repo| std::fs::canonicalize(repo).unwrap_or_else(|_| repo.to_path_buf()));
    for sample in &mut capture.samples {
        for frame in &mut sample.frames {
            frame.file = frame
                .file
                .as_deref()
                .and_then(|file| relativize_file(file, repo_abs.as_deref()));
        }
    }
}

fn last_scope_segment(scope: &str) -> Option<String> {
    scope
        .split([':', '.'])
        .map(str::trim)
        .rfind(|part| !part.is_empty())
        .map(str::to_string)
}

struct SymbolLookup<'a> {
    by_qualified: HashMap<&'a str, Vec<&'a C4Symbol>>,
    by_scope: HashMap<&'a str, HashMap<&'a str, Vec<&'a C4Symbol>>>,
    by_name: HashMap<&'a str, Vec<&'a C4Symbol>>,
}

impl<'a> SymbolLookup<'a> {
    fn build(symbols: impl Iterator<Item = &'a C4Symbol>) -> Self {
        let mut by_qualified: HashMap<&str, Vec<&C4Symbol>> = HashMap::new();
        let mut by_scope: HashMap<&str, HashMap<&str, Vec<&C4Symbol>>> = HashMap::new();
        let mut by_name: HashMap<&str, Vec<&C4Symbol>> = HashMap::new();
        for sym in symbols {
            by_qualified
                .entry(sym.qualified_name.as_str())
                .or_default()
                .push(sym);
            if let Some(scope) = sym.scope.as_deref() {
                by_scope
                    .entry(scope)
                    .or_default()
                    .entry(sym.name.as_str())
                    .or_default()
                    .push(sym);
            }
            by_name.entry(sym.name.as_str()).or_default().push(sym);
        }
        Self {
            by_qualified,
            by_scope,
            by_name,
        }
    }

    fn name_candidates(&self, name: &str) -> Option<&[&'a C4Symbol]> {
        self.by_name.get(name).map(Vec::as_slice)
    }
}

fn match_candidates<'a>(
    candidates: Option<&[&'a C4Symbol]>,
    file: Option<&str>,
) -> (usize, Option<&'a C4Symbol>) {
    let Some(candidates) = candidates else {
        return (0, None);
    };
    let mut count = 0usize;
    let mut found = None;
    for sym in candidates {
        if file.is_none_or(|f| sym.file == f) {
            count += 1;
            if count == 1 {
                found = Some(*sym);
            } else {
                return (2, None);
            }
        }
    }
    (count, found)
}

fn match_symbol_candidates<'a>(
    candidates: Option<&[&'a C4Symbol]>,
    file: Option<&str>,
    stdlib: Option<StdlibLibrary>,
) -> (usize, Option<&'a C4Symbol>) {
    let Some(candidates) = candidates else {
        return (0, None);
    };
    let mut count = 0usize;
    let mut found = None;
    for sym in candidates {
        if file.is_none_or(|f| sym.file == f) && sym.stdlib == stdlib {
            count += 1;
            if count == 1 {
                found = Some(*sym);
            } else {
                return (2, None);
            }
        }
    }
    (count, found)
}

fn unique_ctags_match<'a>(frame: &Frame, lookup: &SymbolLookup<'a>) -> Option<&'a C4Symbol> {
    let file = frame.file.as_deref();
    let qualified: Option<Cow<'_, str>> = match frame.qualified_name.as_deref() {
        Some(qualified) => Some(Cow::Borrowed(qualified)),
        None => frame
            .scope
            .as_ref()
            .map(|scope| Cow::Owned(format!("{scope}::{}", frame.name))),
    };
    if let Some(key) = &qualified {
        let candidates = lookup.by_qualified.get(key.as_ref()).map(Vec::as_slice);
        let (count, found) = match_candidates(candidates, file);
        if count == 1 {
            return found;
        }
        if count > 1 {
            return None;
        }
    }
    if let Some(scope) = frame.scope.as_deref() {
        let candidates = lookup
            .by_scope
            .get(scope)
            .and_then(|names| names.get(frame.name.as_str()))
            .map(Vec::as_slice);
        let (count, found) = match_candidates(candidates, file);
        if count == 1 {
            return found;
        }
        if count > 1 {
            return None;
        }
    }
    let candidates = lookup.name_candidates(frame.name.as_str());
    let (count, found) = match_candidates(candidates, file);
    if count == 1 {
        return found;
    }
    None
}

fn merge_missing_fields(frame: &mut Frame, ctag: &C4Symbol) -> bool {
    let mut changed = false;
    if frame.file.is_none() && !ctag.file.is_empty() {
        frame.file = Some(ctag.file.clone());
        changed = true;
    }
    if frame.line.is_none() && ctag.line.is_some() {
        frame.line = ctag.line;
        changed = true;
    }
    if frame.kind.is_none() && ctag.kind.is_some() {
        frame.kind = ctag.kind.clone();
        changed = true;
    }
    if frame.signature.is_none() && ctag.signature.is_some() {
        frame.signature = ctag.signature.clone();
        changed = true;
    }
    if frame.scope.is_none() && ctag.scope.is_some() {
        frame.scope = ctag.scope.clone();
        changed = true;
    }
    if frame.qualified_name.is_none() && !ctag.qualified_name.is_empty() {
        frame.qualified_name = Some(ctag.qualified_name.clone());
        changed = true;
    }
    changed
}

fn derive_symbol_from_frame(
    frame: &Frame,
    context: &LayerContext,
    raw_stdlib: Option<StdlibLibrary>,
) -> C4Symbol {
    if let Some(file) = &frame.file {
        let tag = CtagsTag {
            name: frame.name.clone(),
            path: file.clone(),
            line: frame.line,
            kind: frame.kind.clone(),
            scope: frame.scope.clone(),
            signature: frame.signature.clone(),
        };
        let mut sym = derive_symbol_with_context(&tag, context);
        if let Some(qualified) = &frame.qualified_name {
            if !qualified.is_empty() && sym.qualified_name != *qualified {
                sym.qualified_name = qualified.clone();
                sym.id = format!("{}::{}", sym.component_id, sanitize_segment(qualified));
            }
        }
        if let Some(is_test) = frame.is_test {
            sym.is_test = is_test;
        }
        sym.stdlib = raw_stdlib.or(sym.stdlib);
        return sym;
    }

    let scope = frame.scope.clone().unwrap_or_default();
    let system = sanitize_segment(&context.system);
    let container = context.root_container.clone();
    let component_raw = last_scope_segment(&scope).unwrap_or_else(|| frame.name.clone());
    let component = sanitize_segment(&component_raw);
    let component_id = format!("{system}:{container}:{component}");
    let qualified_name = frame.qualified_name.clone().unwrap_or_else(|| {
        if scope.is_empty() {
            frame.name.clone()
        } else {
            format!("{scope}::{}", frame.name)
        }
    });
    let id = format!("{component_id}::{}", sanitize_segment(&qualified_name));
    let is_test = frame.is_test.unwrap_or_else(|| {
        is_test_symbol(
            "",
            if scope.is_empty() {
                None
            } else {
                Some(scope.as_str())
            },
        )
    });
    let stdlib = raw_stdlib.or_else(|| classify_parts(Some(&qualified_name), None));
    C4Symbol {
        id,
        component_id,
        system,
        container,
        component,
        name: frame.name.clone(),
        qualified_name,
        scope: if scope.is_empty() { None } else { Some(scope) },
        file: String::new(),
        line: frame.line,
        kind: frame.kind.clone(),
        signature: frame.signature.clone(),
        is_test,
        stdlib,
    }
}

fn find_symbol_id(
    lookup: &SymbolLookup,
    frame: &Frame,
    stdlib: Option<StdlibLibrary>,
) -> Option<String> {
    let file = frame.file.as_deref();
    let candidates = if let Some(qualified) = frame.qualified_name.as_deref() {
        lookup.by_qualified.get(qualified).map(Vec::as_slice)
    } else if let Some(scope) = frame.scope.as_deref() {
        lookup
            .by_scope
            .get(scope)
            .and_then(|names| names.get(frame.name.as_str()))
            .map(Vec::as_slice)
    } else {
        lookup.name_candidates(frame.name.as_str())
    };
    let (count, found) = match_symbol_candidates(candidates, file, stdlib);
    if count == 1 {
        return found.map(|sym| sym.id.clone());
    }
    if count > 1 {
        return None;
    }
    let fallback = lookup.name_candidates(frame.name.as_str());
    let (count, found) = match_symbol_candidates(fallback, file, stdlib);
    if count == 1 {
        return found.map(|sym| sym.id.clone());
    }
    None
}

pub fn resolve_capture(
    mut capture: Capture,
    context: &LayerContext,
    repo: Option<&Path>,
    ctags_tags: Option<&[CtagsTag]>,
) -> ResolvedCapture {
    let raw_stdlib: Vec<Vec<Option<StdlibLibrary>>> = capture
        .samples
        .iter()
        .map(|sample| sample.frames.iter().map(classify_frame).collect())
        .collect();
    normalize_frames(&mut capture, repo);

    let ctags_symbols: Vec<C4Symbol> = ctags_tags
        .map(|tags| {
            tags.iter()
                .map(|tag| derive_symbol_with_context(tag, context))
                .collect()
        })
        .unwrap_or_default();
    let ctags_index = if ctags_symbols.is_empty() {
        None
    } else {
        Some(SymbolIndex::from_symbols(ctags_symbols.clone()))
    };
    let mut ctags_used = false;

    let mut effective: Vec<Frame> = Vec::new();
    let mut effective_stdlib: Vec<Option<StdlibLibrary>> = Vec::new();
    let mut effective_indices: HashMap<FrameKey, usize> = HashMap::new();
    let mut ctags_lookup: Option<SymbolLookup> = None;
    let mut frame_effective: Vec<Option<Vec<Option<usize>>>> =
        Vec::with_capacity(capture.samples.len());
    for (sample, sample_stdlib) in capture.samples.iter().zip(raw_stdlib.iter()) {
        let mut per_frame: Option<Vec<Option<usize>>> = None;
        for (frame_idx, frame) in sample.frames.iter().enumerate() {
            let raw_lib = sample_stdlib.get(frame_idx).copied().flatten();
            if frame.needs_ctags() {
                let std_without_ctags = raw_lib.is_some()
                    && ctags_index
                        .as_ref()
                        .is_none_or(|index| index.resolve_frame(&frame.name).is_none());
                if !std_without_ctags {
                    if let Some(entries) = per_frame.as_mut() {
                        entries.push(None);
                    }
                    continue;
                }
            }
            let entries = per_frame.get_or_insert_with(|| vec![None; frame_idx]);
            let (name, qualified_name, scope, file) = frame.identity();
            let key = (name, qualified_name, scope, file, raw_lib);
            let idx = if let Some(&idx) = effective_indices.get(&key) {
                idx
            } else {
                let mut merged = frame.clone();
                if raw_lib.is_none() && !frame.needs_ctags() {
                    let lookup = ctags_lookup
                        .get_or_insert_with(|| SymbolLookup::build(ctags_symbols.iter()));
                    if let Some(matched) = unique_ctags_match(&merged, lookup) {
                        if merge_missing_fields(&mut merged, matched) {
                            ctags_used = true;
                        }
                    }
                }
                let idx = effective.len();
                effective.push(merged);
                effective_stdlib.push(raw_lib);
                effective_indices.insert(key, idx);
                idx
            };
            entries.push(Some(idx));
        }
        frame_effective.push(per_frame);
    }

    let adapter_symbols: Vec<C4Symbol> = effective
        .iter()
        .zip(effective_stdlib.iter())
        .map(|(frame, raw_lib)| derive_symbol_from_frame(frame, context, *raw_lib))
        .collect();
    let extra_ctags: Vec<C4Symbol> = {
        let adapter_keys: HashSet<(&str, &str)> = adapter_symbols
            .iter()
            .map(|sym| (sym.id.as_str(), sym.file.as_str()))
            .collect();
        ctags_symbols
            .iter()
            .filter(|ctag| !adapter_keys.contains(&(ctag.id.as_str(), ctag.file.as_str())))
            .cloned()
            .collect()
    };
    let mut combined_symbols = adapter_symbols;
    combined_symbols.extend(extra_ctags);
    let index = SymbolIndex::from_symbols(combined_symbols);
    let effective_ids: Vec<Option<String>> = if effective.is_empty() {
        Vec::new()
    } else {
        let index_lookup = SymbolLookup::build(index.symbols());
        effective
            .iter()
            .zip(effective_stdlib.iter())
            .map(|(frame, raw_lib)| find_symbol_id(&index_lookup, frame, *raw_lib))
            .collect()
    };

    let mut samples = Vec::with_capacity(capture.samples.len());
    for (sample, per_frame) in capture.samples.iter().zip(frame_effective) {
        let frame_count = sample.frames.len();
        let mut symbol_ids = Vec::new();
        for (frame_idx, frame) in sample.frames.iter().enumerate() {
            let effective_idx = per_frame.as_ref().and_then(|entries| entries[frame_idx]);
            let id = match effective_idx {
                Some(idx) => effective_ids[idx].clone(),
                None => {
                    let found = ctags_index
                        .as_ref()
                        .and_then(|idx| idx.resolve_frame(&frame.name))
                        .map(|sym| sym.id.clone());
                    if found.is_some() {
                        ctags_used = true;
                    }
                    found
                }
            };
            if let Some(id) = id {
                symbol_ids.push(id);
            }
        }
        samples.push(ResolvedSample {
            symbol_ids,
            frame_count,
            weight: sample.weight,
        });
    }

    ResolvedCapture {
        format: capture.format.to_string(),
        samples,
        index,
        ctags_used,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::adapters::{Capture, CaptureSample, Frame};
    use crate::ctags_input::CtagsTag;
    use crate::layers::LayerContext;

    fn frame(name: &str, file: Option<&str>, scope: Option<&str>) -> Frame {
        Frame {
            name: name.to_string(),
            qualified_name: None,
            scope: scope.map(str::to_string),
            file: file.map(str::to_string),
            line: None,
            kind: None,
            signature: None,
            is_test: None,
        }
    }

    fn capture(frames: Vec<Frame>) -> Capture {
        Capture {
            format: "pprof",
            samples: vec![CaptureSample { frames, weight: 5 }],
        }
    }

    fn tag(name: &str, path: &str, line: u32, scope: Option<&str>) -> CtagsTag {
        CtagsTag {
            name: name.to_string(),
            path: path.to_string(),
            line: Some(line),
            kind: Some("function".to_string()),
            scope: scope.map(str::to_string),
            signature: Some("()".to_string()),
        }
    }

    #[test]
    fn derives_hierarchy_from_metadata_file_and_preserves_crate_src_paths() {
        let ctx = LayerContext::default();
        let cap = capture(vec![frame(
            "create_order",
            Some("billing-service/src/jobs/jobs.rs"),
            None,
        )]);
        let resolved = resolve_capture(cap, &ctx, None, None);
        assert!(!resolved.ctags_used);
        assert_eq!(resolved.samples[0].symbol_ids.len(), 1);
        let sym = resolved
            .index
            .get(&resolved.samples[0].symbol_ids[0])
            .unwrap();
        assert_eq!(sym.container, "billing-service");
        assert_eq!(sym.component, "jobs");
        assert_eq!(sym.file, "billing-service/src/jobs/jobs.rs");
    }

    #[test]
    fn relativizes_repo_urls_and_absolute_paths_without_repo() {
        let ctx = LayerContext::default();
        let cap = capture(vec![frame(
            "create_order",
            Some("file:///repo/billing-service/src/jobs/jobs.rs?x=1"),
            None,
        )]);
        let resolved = resolve_capture(cap, &ctx, Some(Path::new("/repo")), None);
        let sym = resolved
            .index
            .get(&resolved.samples[0].symbol_ids[0])
            .unwrap();
        assert_eq!(sym.file, "billing-service/src/jobs/jobs.rs");
        assert_eq!(sym.container, "billing-service");

        let cap = capture(vec![frame(
            "create_order",
            Some("/repo/billing-service/src/jobs/jobs.rs"),
            None,
        )]);
        let resolved = resolve_capture(cap, &ctx, None, None);
        let sym = resolved
            .index
            .get(&resolved.samples[0].symbol_ids[0])
            .unwrap();
        assert_eq!(sym.file, "jobs.rs");
        assert_eq!(sym.container, "core");
    }

    #[test]
    fn scope_only_component_uses_last_scope_segment() {
        let ctx = LayerContext::default();
        let mut f = frame("createOrder", None, Some("com.acme.OrderService"));
        f.qualified_name = Some("com.acme.OrderService::createOrder".to_string());
        let resolved = resolve_capture(capture(vec![f]), &ctx, None, None);
        assert!(!resolved.ctags_used);
        let sym = resolved
            .index
            .get(&resolved.samples[0].symbol_ids[0])
            .unwrap();
        assert_eq!(sym.container, "core");
        assert_eq!(sym.component, "OrderService");
    }

    #[test]
    fn ctags_enriches_missing_fields_and_metadata_wins() {
        let ctx = LayerContext::default();
        let tags = [tag("create_order", "src/api/orders.py", 3, None)];
        let mut f = frame("create_order", Some("src/api/orders.py"), None);
        f.line = Some(99);
        let resolved = resolve_capture(capture(vec![f]), &ctx, None, Some(&tags));
        assert!(resolved.ctags_used);
        let sym = resolved
            .index
            .get(&resolved.samples[0].symbol_ids[0])
            .unwrap();
        assert_eq!(sym.line, Some(99), "adapter line wins");
        assert_eq!(sym.kind.as_deref(), Some("function"));
        assert_eq!(sym.signature.as_deref(), Some("()"));

        let mut complete = frame("create_order", Some("src/api/orders.py"), None);
        complete.qualified_name = Some("create_order".to_string());
        complete.line = Some(3);
        complete.kind = Some("method".to_string());
        complete.signature = Some("(x)".to_string());
        let resolved = resolve_capture(capture(vec![complete]), &ctx, None, Some(&tags));
        assert!(!resolved.ctags_used, "ctags matched but filled no field");
    }

    #[test]
    fn metadata_and_folded_ctags_resolve_to_same_id() {
        let ctx = LayerContext::default();
        let tags = [tag("create_order", "src/api/orders.py", 3, None)];
        let metadata = resolve_capture(
            capture(vec![Frame {
                qualified_name: Some("create_order".to_string()),
                ..frame("create_order", Some("src/api/orders.py"), None)
            }]),
            &ctx,
            None,
            None,
        );
        let folded = resolve_capture(
            Capture {
                format: "folded",
                samples: vec![CaptureSample {
                    frames: vec![Frame::named("create_order")],
                    weight: 5,
                }],
            },
            &ctx,
            None,
            Some(&tags),
        );
        assert_eq!(metadata.samples[0].symbol_ids, folded.samples[0].symbol_ids);
        assert_eq!(
            metadata.samples[0].symbol_ids[0],
            "repo:core:orders::create_order"
        );
        assert!(folded.ctags_used);
    }

    #[test]
    fn name_only_frame_without_ctags_stays_unresolved() {
        let ctx = LayerContext::default();
        let cap = Capture {
            format: "folded",
            samples: vec![CaptureSample {
                frames: vec![Frame::named("create_order")],
                weight: 1,
            }],
        };
        let resolved = resolve_capture(cap, &ctx, None, None);
        assert!(resolved.samples[0].symbol_ids.is_empty());
        assert_eq!(resolved.samples[0].frame_count, 1);
        assert!(!resolved.ctags_used);
    }

    #[test]
    fn raw_stdlib_classification_survives_path_normalization() {
        let ctx = LayerContext::default();
        let cap = capture(vec![frame(
            "read",
            Some("/toolchain/lib/rustlib/src/rust/library/std/src/fs.rs"),
            None,
        )]);
        let resolved = resolve_capture(cap, &ctx, None, None);
        assert_eq!(resolved.samples[0].symbol_ids.len(), 1);
        let sym = resolved
            .index
            .get(&resolved.samples[0].symbol_ids[0])
            .unwrap();
        assert_eq!(sym.file, "fs.rs");
        assert_eq!(sym.stdlib, Some(crate::stdlib::RUST_STD));
    }

    #[test]
    fn basename_collision_between_stdlib_and_project_does_not_merge() {
        let ctx = LayerContext::default();
        let cap = capture(vec![
            frame(
                "read",
                Some("/toolchain/lib/rustlib/src/rust/library/std/src/fs.rs"),
                None,
            ),
            frame("read", Some("/repo/src/fs.rs"), None),
        ]);
        let resolved = resolve_capture(cap, &ctx, None, None);
        assert_eq!(resolved.samples[0].symbol_ids.len(), 2);
        let std_id = &resolved.samples[0].symbol_ids[0];
        let project_id = &resolved.samples[0].symbol_ids[1];
        assert_ne!(std_id, project_id);
        let std_sym = resolved.index.get(std_id).unwrap();
        let project_sym = resolved.index.get(project_id).unwrap();
        assert_eq!(std_sym.stdlib, Some(crate::stdlib::RUST_STD));
        assert_eq!(project_sym.stdlib, None);
        assert_eq!(std_sym.file, "fs.rs");
        assert_eq!(project_sym.file, "fs.rs");
    }

    #[test]
    fn folded_stdlib_name_resolves_without_ctags() {
        let ctx = LayerContext::default();
        let cap = Capture {
            format: "folded",
            samples: vec![CaptureSample {
                frames: vec![Frame::named("std::fs::read")],
                weight: 3,
            }],
        };
        let resolved = resolve_capture(cap, &ctx, None, None);
        assert!(!resolved.ctags_used);
        assert_eq!(resolved.samples[0].symbol_ids.len(), 1);
        let sym = resolved
            .index
            .get(&resolved.samples[0].symbol_ids[0])
            .unwrap();
        assert_eq!(sym.qualified_name, "std::fs::read");
        assert_eq!(sym.stdlib, Some(crate::stdlib::RUST_STD));
    }

    #[test]
    fn folded_stdlib_name_prefers_ctags_project_match() {
        let ctx = LayerContext::default();
        let tags = [tag("read", "src/project.rs", 12, Some("fs"))];
        let cap = Capture {
            format: "folded",
            samples: vec![CaptureSample {
                frames: vec![Frame::named("std::fs::read")],
                weight: 4,
            }],
        };
        let resolved = resolve_capture(cap, &ctx, None, Some(&tags));
        assert!(resolved.ctags_used);
        assert_eq!(resolved.samples[0].symbol_ids.len(), 1);
        let sym = resolved
            .index
            .get(&resolved.samples[0].symbol_ids[0])
            .unwrap();
        assert_eq!(sym.file, "src/project.rs");
        assert_eq!(sym.qualified_name, "fs::read");
        assert_eq!(sym.stdlib, None);
    }

    #[test]
    fn clean_adapter_file_handles_urls_and_escapes() {
        assert_eq!(
            crate::util::clean_adapter_file("file:///tmp/a%20b.py").as_deref(),
            Some("/tmp/a b.py")
        );
        assert_eq!(crate::util::clean_adapter_file("webpack:///src/a.ts"), None);
        assert_eq!(crate::util::clean_adapter_file("node:internal/x"), None);
    }
}
