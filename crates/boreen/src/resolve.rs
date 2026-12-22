use crate::adapters::{Capture, Frame};
use crate::ctags_input::CtagsTag;
use crate::layers::{
    derive_symbol_with_context, is_test_symbol, C4Symbol, LayerContext, SymbolIndex,
};
use crate::profile_input::ResolvedSample;
use crate::util::{clean_adapter_file, sanitize_segment};
use std::collections::BTreeMap;
use std::path::Path;

#[derive(Debug, Clone)]
pub struct ResolvedCapture {
    pub format: String,
    pub samples: Vec<ResolvedSample>,
    pub index: SymbolIndex,
    pub ctags_used: bool,
}

type FrameKey = (String, Option<String>, Option<String>, Option<String>);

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

fn unique_ctags_match<'a>(frame: &Frame, symbols: &'a [C4Symbol]) -> Option<&'a C4Symbol> {
    let file_ok = |sym: &C4Symbol| frame.file.as_deref().is_none_or(|f| sym.file == f);
    let qualified = frame.qualified_name.clone().or_else(|| {
        frame
            .scope
            .as_ref()
            .map(|scope| format!("{scope}::{}", frame.name))
    });
    if let Some(key) = &qualified {
        let mut matches: Vec<&C4Symbol> = symbols
            .iter()
            .filter(|sym| sym.qualified_name == *key && file_ok(sym))
            .collect();
        if matches.len() == 1 {
            return matches.pop();
        }
        if matches.len() > 1 {
            return None;
        }
    }
    if let Some(scope) = &frame.scope {
        let mut matches: Vec<&C4Symbol> = symbols
            .iter()
            .filter(|sym| {
                sym.scope.as_deref() == Some(scope.as_str())
                    && sym.name == frame.name
                    && file_ok(sym)
            })
            .collect();
        if matches.len() == 1 {
            return matches.pop();
        }
        if matches.len() > 1 {
            return None;
        }
    }
    let by_name: Vec<&C4Symbol> = symbols
        .iter()
        .filter(|sym| sym.name == frame.name && file_ok(sym))
        .collect();
    if by_name.len() == 1 {
        return by_name.into_iter().next();
    }
    if by_name.is_empty() && frame.file.is_none() {
        let global: Vec<&C4Symbol> = symbols
            .iter()
            .filter(|sym| sym.name == frame.name)
            .collect();
        if global.len() == 1 {
            return global.into_iter().next();
        }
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

fn derive_symbol_from_frame(frame: &Frame, context: &LayerContext) -> C4Symbol {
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
    }
}

fn find_symbol_id(index: &SymbolIndex, frame: &Frame) -> Option<String> {
    let matches = |sym: &&C4Symbol| {
        let name_ok = if let Some(qualified) = &frame.qualified_name {
            sym.qualified_name == *qualified
        } else if let Some(scope) = &frame.scope {
            sym.scope.as_deref() == Some(scope.as_str()) && sym.name == frame.name
        } else {
            sym.name == frame.name
        };
        let file_ok = frame.file.as_deref().is_none_or(|file| sym.file == file);
        name_ok && file_ok
    };
    let candidates: Vec<&C4Symbol> = index.symbols().filter(matches).collect();
    if candidates.len() == 1 {
        return Some(candidates[0].id.clone());
    }
    if candidates.is_empty() {
        let fallback: Vec<&C4Symbol> = index
            .symbols()
            .filter(|sym| {
                sym.name == frame.name && frame.file.as_deref().is_none_or(|file| sym.file == file)
            })
            .collect();
        if fallback.len() == 1 {
            return Some(fallback[0].id.clone());
        }
    }
    None
}

pub fn resolve_capture(
    mut capture: Capture,
    context: &LayerContext,
    repo: Option<&Path>,
    ctags_tags: Option<&[CtagsTag]>,
) -> ResolvedCapture {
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

    let mut effective: BTreeMap<FrameKey, Frame> = BTreeMap::new();
    for sample in &capture.samples {
        for frame in &sample.frames {
            if frame.needs_ctags() {
                continue;
            }
            let key = frame.identity();
            if effective.contains_key(&key) {
                continue;
            }
            let mut merged = frame.clone();
            if let Some(matched) = unique_ctags_match(&merged, &ctags_symbols) {
                if merge_missing_fields(&mut merged, matched) {
                    ctags_used = true;
                }
            }
            effective.insert(key, merged);
        }
    }

    let adapter_symbols: Vec<C4Symbol> = effective
        .values()
        .map(|frame| derive_symbol_from_frame(frame, context))
        .collect();
    let mut combined_symbols = adapter_symbols.clone();
    for ctag in &ctags_symbols {
        let duplicate = adapter_symbols
            .iter()
            .any(|adapter| adapter.id == ctag.id && adapter.file == ctag.file);
        if !duplicate {
            combined_symbols.push(ctag.clone());
        }
    }
    let index = SymbolIndex::from_symbols(combined_symbols);

    let effective_ids: BTreeMap<FrameKey, String> = effective
        .iter()
        .filter_map(|(key, frame)| find_symbol_id(&index, frame).map(|id| (key.clone(), id)))
        .collect();

    let mut samples = Vec::with_capacity(capture.samples.len());
    for sample in &capture.samples {
        let frame_count = sample.frames.len();
        let mut symbol_ids = Vec::new();
        for frame in &sample.frames {
            let id = if frame.needs_ctags() {
                let found = ctags_index
                    .as_ref()
                    .and_then(|idx| idx.resolve_frame(&frame.name))
                    .map(|sym| sym.id.clone());
                if found.is_some() {
                    ctags_used = true;
                }
                found
            } else {
                effective_ids.get(&frame.identity()).cloned()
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
    fn clean_adapter_file_handles_urls_and_escapes() {
        assert_eq!(
            crate::util::clean_adapter_file("file:///tmp/a%20b.py").as_deref(),
            Some("/tmp/a b.py")
        );
        assert_eq!(crate::util::clean_adapter_file("webpack:///src/a.ts"), None);
        assert_eq!(crate::util::clean_adapter_file("node:internal/x"), None);
    }
}
