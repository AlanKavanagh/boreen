use crate::ctags_input::CtagsTag;
use crate::stdlib::{classify_parts, StdlibLibrary};
use crate::util::{normalize_path, sanitize_segment};
use serde::{Deserialize, Serialize};
use std::borrow::Cow;
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Layer {
    System,
    Container,
    Component,
    Symbol,
}

impl Layer {
    pub const ALL: [Layer; 4] = [
        Layer::System,
        Layer::Container,
        Layer::Component,
        Layer::Symbol,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Layer::System => "system",
            Layer::Container => "container",
            Layer::Component => "component",
            Layer::Symbol => "symbol",
        }
    }
}

/// Repository-level naming context for the automatic hierarchy.
/// A standalone repo/binary is one System; crates/top-level modules are Containers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LayerContext {
    pub system: String,
    pub root_container: String,
}

impl Default for LayerContext {
    fn default() -> Self {
        Self {
            system: "repo".to_string(),
            root_container: "core".to_string(),
        }
    }
}

impl LayerContext {
    pub fn new(system: impl Into<String>, root_container: impl Into<String>) -> Self {
        Self {
            system: sanitize_segment(&system.into()),
            root_container: sanitize_segment(&root_container.into()),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct C4Symbol {
    /// `system:container:component::qualified_symbol`
    pub id: String,
    /// `system:container:component`
    pub component_id: String,
    pub system: String,
    pub container: String,
    pub component: String,
    pub name: String,
    pub qualified_name: String,
    pub scope: Option<String>,
    pub file: String,
    pub line: Option<u32>,
    pub kind: Option<String>,
    pub signature: Option<String>,
    pub is_test: bool,
    pub stdlib: Option<StdlibLibrary>,
}

impl C4Symbol {
    pub fn layer_id_borrowed(&self, layer: Layer) -> Cow<'_, str> {
        match layer {
            Layer::System => Cow::Borrowed(self.system.as_str()),
            Layer::Container => Cow::Owned(format!("{}:{}", self.system, self.container)),
            Layer::Component => Cow::Borrowed(self.component_id.as_str()),
            Layer::Symbol => Cow::Borrowed(self.id.as_str()),
        }
    }

    pub fn layer_id(&self, layer: Layer) -> String {
        self.layer_id_borrowed(layer).into_owned()
    }
}

fn file_stem(file_name: &str) -> &str {
    match file_name.rsplit_once('.') {
        Some((stem, _ext)) if !stem.is_empty() => stem,
        _ => file_name,
    }
}

fn top_scope<'a>(scope: &'a str, container: &str, system: &str) -> Option<&'a str> {
    let mut trimmed = scope.trim();
    loop {
        let before = trimmed;
        trimmed =
            trimmed.trim_start_matches(|c: char| c.is_whitespace() || matches!(c, '<' | '&' | '*'));
        trimmed = trimmed
            .strip_prefix("mut ")
            .or_else(|| trimmed.strip_prefix("dyn "))
            .map(str::trim_start)
            .unwrap_or(trimmed);
        if trimmed == before {
            break;
        }
    }
    let mut segments = trimmed
        .split("::")
        .flat_map(|part| part.split('.'))
        .map(str::trim)
        .filter(|part| !part.is_empty());
    let first = segments.next()?;
    if first == container || first == system {
        segments.next()
    } else {
        Some(first)
    }
}

/// Resolve repository path layout to (container, file stem).
/// System is always the single repo/binary context; crates or top-level buckets
/// become containers, and module/file scopes become components.
fn container_and_stem(file: &str, context: &LayerContext) -> (String, String) {
    let segments: Vec<&str> = file
        .split('/')
        .filter(|p| !p.is_empty() && *p != ".")
        .collect();
    let (file_name, dirs) = match segments.split_last() {
        Some((last, rest)) => (*last, rest.to_vec()),
        None => ("unknown", Vec::new()),
    };
    let stem = file_stem(file_name);

    // crates/<crate>/src/... or crates/<crate>/...
    if dirs.first().copied() == Some("crates") && dirs.len() >= 2 {
        let container = sanitize_segment(dirs[1]);
        return (container, sanitize_segment(stem));
    }
    // src/... belongs to the root crate/container.
    if dirs.first().copied() == Some("src") {
        return (context.root_container.clone(), sanitize_segment(stem));
    }
    // <crate>/src/... is a sibling crate/container.
    if dirs.len() >= 2 && dirs[1] == "src" {
        return (sanitize_segment(dirs[0]), sanitize_segment(stem));
    }
    // tests/, benches/, examples/ are their own top-level buckets.
    if matches!(
        dirs.first().copied(),
        Some("tests" | "benches" | "examples")
    ) {
        return (sanitize_segment(dirs[0]), sanitize_segment(stem));
    }
    // Flat file at repo root belongs to the root container.
    if dirs.is_empty() {
        return (context.root_container.clone(), sanitize_segment(stem));
    }
    // Generic repository: first directory is the container bucket.
    (sanitize_segment(dirs[0]), sanitize_segment(stem))
}

/// Heuristic test/benchmark classification used by report filters.
pub fn is_test_symbol(file: &str, scope: Option<&str>) -> bool {
    let lower = file.to_ascii_lowercase();
    let segments: Vec<&str> = lower.split('/').filter(|s| !s.is_empty()).collect();
    if segments.iter().any(|seg| {
        matches!(
            *seg,
            "tests" | "test" | "__tests__" | "benches" | "benchmarks"
        )
    }) {
        return true;
    }
    if let Some(file_name) = segments.last() {
        let stem = file_name.split('.').next().unwrap_or(file_name);
        if stem.starts_with("test_")
            || stem.ends_with("_test")
            || stem.ends_with("_tests")
            || file_name.contains(".test.")
            || file_name.contains(".spec.")
        {
            return true;
        }
    }
    if let Some(scope) = scope {
        for part in scope.split(|c| c == ':' || c == '.') {
            let p = part.trim().to_ascii_lowercase();
            if matches!(
                p.as_str(),
                "tests" | "test" | "__tests__" | "benches" | "benchmarks"
            ) {
                return true;
            }
        }
    }
    false
}

/// Derive a symbol and its automatic C4-inspired hierarchy from one ctags tag.
pub fn derive_symbol_with_context(tag: &CtagsTag, context: &LayerContext) -> C4Symbol {
    let file = normalize_path(&tag.path);
    let system = sanitize_segment(&context.system);
    let (container, stem_component) = container_and_stem(&file, context);

    let scope = tag
        .scope
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);
    let component = scope
        .as_deref()
        .and_then(|scope| top_scope(scope, &container, &system))
        .map(sanitize_segment)
        .filter(|c| c != "unknown")
        .unwrap_or(stem_component);
    let component_id = format!("{system}:{container}:{component}");

    let qualified_name = match &scope {
        Some(scope) => format!("{scope}::{}", tag.name),
        None => tag.name.clone(),
    };
    let symbol_segment = sanitize_segment(&qualified_name);
    let id = format!("{component_id}::{symbol_segment}");
    let is_test = is_test_symbol(&file, scope.as_deref());
    let stdlib = classify_parts(Some(&qualified_name), Some(&file));

    C4Symbol {
        id,
        component_id,
        system,
        container,
        component,
        name: tag.name.clone(),
        qualified_name,
        scope,
        file,
        line: tag.line,
        kind: tag.kind.clone(),
        signature: tag.signature.clone(),
        is_test,
        stdlib,
    }
}

pub fn derive_symbol(tag: &CtagsTag) -> C4Symbol {
    derive_symbol_with_context(tag, &LayerContext::default())
}

fn clean_runtime_frame(raw: &str) -> String {
    const SUFFIXES: [&str; 3] = [
        "::{{closure}}",
        "::_$u7b$$u7b$closure$u7d$$u7d$",
        "::_$u7b$$u7b$shim$u7d$$u7d$",
    ];
    let mut key = raw.trim().to_string();
    loop {
        let before = key.len();
        if let Some(idx) = key.rfind("::h") {
            let suffix = &key[idx + 3..];
            if suffix.len() >= 16 && suffix.bytes().all(|b| b.is_ascii_hexdigit()) {
                key.truncate(idx);
            }
        }
        let mut stripped = true;
        while stripped {
            stripped = false;
            for suffix in SUFFIXES {
                if let Some(len) = key.strip_suffix(suffix).map(str::len) {
                    key.truncate(len);
                    stripped = true;
                }
            }
        }
        if key.len() == before {
            break;
        }
    }
    key
}

/// Deterministic per-side symbol index used for frame resolution.
#[derive(Debug, Clone, Default)]
pub struct SymbolIndex {
    by_id: BTreeMap<String, C4Symbol>,
    qualified: BTreeMap<String, Vec<String>>,
    unqualified: BTreeMap<String, Vec<String>>,
}

impl SymbolIndex {
    pub fn from_tags(tags: &[CtagsTag]) -> Self {
        Self::from_tags_with_context(tags, &LayerContext::default())
    }

    pub fn from_tags_with_context(tags: &[CtagsTag], context: &LayerContext) -> Self {
        let symbols: Vec<C4Symbol> = tags
            .iter()
            .map(|tag| derive_symbol_with_context(tag, context))
            .collect();
        Self::from_symbols(symbols)
    }

    pub fn from_symbols(symbols: Vec<C4Symbol>) -> Self {
        // Group symbols by base symbol ID, then deduplicate within each file.
        // If the same qualified symbol ID appears in multiple files (for example
        // platform-specific impls of the same type), suffix each ID with its file
        // so both symbols remain addressable and can be disambiguated by path.
        let mut grouped: BTreeMap<String, BTreeMap<(String, Option<&'static str>), C4Symbol>> =
            BTreeMap::new();
        for sym in symbols {
            let base_id = sym.id.clone();
            let file = sym.file.clone();
            let stdkey = sym.stdlib.map(|library| library.key);
            let files = grouped.entry(base_id).or_default();
            let identity = (file, stdkey);
            match files.get(&identity) {
                None => {
                    files.insert(identity, sym);
                }
                Some(existing) => {
                    let existing_key = (
                        existing.line.is_none(),
                        existing.line.unwrap_or(0),
                        existing.kind.as_deref().unwrap_or(""),
                        existing.signature.as_deref().unwrap_or(""),
                    );
                    let new_key = (
                        sym.line.is_none(),
                        sym.line.unwrap_or(0),
                        sym.kind.as_deref().unwrap_or(""),
                        sym.signature.as_deref().unwrap_or(""),
                    );
                    if new_key < existing_key {
                        files.insert(identity, sym);
                    }
                }
            }
        }

        let mut by_id: BTreeMap<String, C4Symbol> = BTreeMap::new();
        for (base_id, files) in grouped {
            if files.len() == 1 {
                let sym = files.into_values().next().unwrap();
                by_id.insert(base_id, sym);
            } else {
                for ((file, stdkey), mut sym) in files {
                    sym.id = match stdkey {
                        Some(key) => {
                            format!("{base_id}@{}@stdlib_{}", sanitize_segment(&file), key)
                        }
                        None => format!("{base_id}@{}", sanitize_segment(&file)),
                    };
                    by_id.insert(sym.id.clone(), sym);
                }
            }
        }

        let mut qualified: BTreeMap<String, Vec<String>> = BTreeMap::new();
        let mut unqualified: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for sym in by_id.values() {
            let push_unique = |map: &mut BTreeMap<String, Vec<String>>, key: String| {
                let entry = map.entry(key).or_default();
                if entry.last().map(String::as_str) != Some(sym.id.as_str()) {
                    entry.push(sym.id.clone());
                }
            };
            if let Some(scope) = &sym.scope {
                push_unique(&mut qualified, format!("{scope}::{}", sym.name));
                push_unique(&mut qualified, format!("{scope}.{}", sym.name));
            }
            push_unique(&mut unqualified, sym.name.clone());
        }

        Self {
            by_id,
            qualified,
            unqualified,
        }
    }

    pub fn get(&self, id: &str) -> Option<&C4Symbol> {
        self.by_id.get(id)
    }

    pub fn symbols(&self) -> impl Iterator<Item = &C4Symbol> {
        self.by_id.values()
    }

    pub fn len(&self) -> usize {
        self.by_id.len()
    }

    pub fn is_empty(&self) -> bool {
        self.by_id.is_empty()
    }

    /// Resolve one folded profile frame.
    /// Exact qualified/unqualified names win; runtime symbol paths with extra
    /// crate/module prefixes, Rust hash suffixes, or closure suffixes fall back
    /// to the most specific unique ctags match. Ambiguity drops the frame.
    pub fn resolve_frame(&self, raw_frame: &str) -> Option<&C4Symbol> {
        let mut key = raw_frame.trim();
        while let Some(stripped) = key.strip_suffix("()") {
            key = stripped.trim_end();
        }
        if key.is_empty() {
            return None;
        }
        if let Some(found) = self.lookup_exact(key) {
            return Some(found);
        }
        let cleaned = clean_runtime_frame(key);
        if cleaned != key && !cleaned.is_empty() {
            if let Some(found) = self.lookup_exact(&cleaned) {
                return Some(found);
            }
            if let Some(found) = self.lookup_suffix(&cleaned) {
                return Some(found);
            }
        }
        self.lookup_suffix(key)
    }

    fn lookup_exact(&self, key: &str) -> Option<&C4Symbol> {
        if let Some(ids) = self.qualified.get(key) {
            if ids.len() == 1 {
                return self.by_id.get(&ids[0]);
            }
            return None;
        }
        if let Some(ids) = self.unqualified.get(key) {
            if ids.len() == 1 {
                return self.by_id.get(&ids[0]);
            }
        }
        None
    }

    fn lookup_suffix(&self, key: &str) -> Option<&C4Symbol> {
        let bytes = key.as_bytes();
        let mut pos = 0usize;
        while pos + 2 < bytes.len() {
            if bytes[pos] == b':' && bytes[pos + 1] == b':' {
                let candidate = &key[pos + 2..];
                if let Some(ids) = self.qualified.get(candidate) {
                    return self.disambiguate(ids, &key[..pos]);
                }
            }
            pos += 1;
        }
        let last_start = key.rfind("::").map(|i| i + 2).unwrap_or(0);
        let last = &key[last_start..];
        if last != key {
            if let Some(ids) = self.qualified.get(last) {
                return self.disambiguate(ids, &key[..last_start]);
            }
            if let Some(ids) = self.unqualified.get(last) {
                return self.disambiguate(ids, &key[..last_start]);
            }
        }
        None
    }

    fn disambiguate<'a>(&'a self, ids: &[String], prefix: &str) -> Option<&'a C4Symbol> {
        if ids.len() == 1 {
            return self.by_id.get(&ids[0]);
        }
        let terms: Vec<String> = prefix
            .split("::")
            .map(str::trim)
            .filter(|t| t.len() >= 3)
            .map(str::to_ascii_lowercase)
            .collect();
        if terms.is_empty() {
            return None;
        }
        let mut scored: Vec<(usize, &str)> = Vec::with_capacity(ids.len());
        for id in ids {
            let sym = self.by_id.get(id)?;
            let file_lower = sym.file.to_ascii_lowercase();
            let score = terms
                .iter()
                .filter(|term| file_lower.contains(term.as_str()))
                .count();
            scored.push((score, id.as_str()));
        }
        scored.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(b.1)));
        let best = scored.first()?;
        if best.0 == 0 {
            return None;
        }
        if scored.iter().filter(|(s, _)| *s == best.0).count() == 1 {
            self.by_id.get(best.1)
        } else {
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tag(name: &str, path: &str, scope: Option<&str>, line: Option<u32>) -> CtagsTag {
        CtagsTag {
            name: name.to_string(),
            path: path.to_string(),
            line,
            kind: Some("function".to_string()),
            scope: scope.map(str::to_string),
            signature: None,
        }
    }

    fn repo_context() -> LayerContext {
        LayerContext::new("acme", "acme_core")
    }

    #[test]
    fn derives_single_system_and_root_crate_container() {
        let sym = derive_symbol(&tag(
            "create_order",
            "src/api/orders/orders.py",
            None,
            Some(12),
        ));
        assert_eq!(sym.system, "repo");
        assert_eq!(sym.container, "core");
        assert_eq!(sym.component, "orders");
        assert_eq!(sym.component_id, "repo:core:orders");
        assert_eq!(sym.qualified_name, "create_order");
        assert_eq!(sym.id, "repo:core:orders::create_order");
        assert_eq!(sym.file, "src/api/orders/orders.py");
        assert_eq!(sym.line, Some(12));
    }

    #[test]
    fn repo_context_replaces_generic_system_and_core() {
        let sym = derive_symbol_with_context(
            &tag("query_blocking", "src/handlers/query.rs", None, Some(10)),
            &repo_context(),
        );
        assert_eq!(sym.system, "acme");
        assert_eq!(sym.container, "acme_core");
        assert_eq!(sym.component, "query");
        assert_eq!(sym.component_id, "acme:acme_core:query");
    }

    #[test]
    fn subcrates_and_top_level_buckets_are_containers() {
        let worktree = |path: &str| {
            derive_symbol_with_context(&tag("run", path, None, Some(1)), &repo_context())
        };
        let server = worktree("billing-service/src/jobs/jobs.rs");
        assert_eq!(server.system, "acme");
        assert_eq!(server.container, "billing-service");
        assert_eq!(server.component, "jobs");
        let crate_dir = worktree("crates/cool/src/lib.rs");
        assert_eq!(crate_dir.container, "cool");
        assert_eq!(crate_dir.component, "lib");
        let tests = worktree("tests/gauntlet_merkle.rs");
        assert_eq!(tests.container, "tests");
        assert_eq!(tests.component, "gauntlet_merkle");
        let benches = worktree("benches/throughput.rs");
        assert_eq!(benches.container, "benches");
        assert_eq!(benches.component, "throughput");
    }

    #[test]
    fn derives_method_with_scope() {
        let sym = derive_symbol_with_context(
            &tag(
                "create_order",
                "src/api/orders/service.py",
                Some("OrderService"),
                Some(3),
            ),
            &repo_context(),
        );
        assert_eq!(sym.component, "OrderService");
        assert_eq!(sym.component_id, "acme:acme_core:OrderService");
        assert_eq!(sym.qualified_name, "OrderService::create_order");
        assert_eq!(
            sym.id,
            "acme:acme_core:OrderService::OrderService__create_order"
        );
    }

    #[test]
    fn pprof_rust_scopes_derive_readable_components() {
        let context = LayerContext::new("boreen", "core");
        let base64 = derive_symbol_with_context(
            &tag(
                "base64_encode",
                "crates/boreen/src/diagram.rs",
                Some("boreen::diagram"),
                Some(79),
            ),
            &context,
        );
        assert_eq!(base64.component, "diagram");
        assert_eq!(base64.qualified_name, "boreen::diagram::base64_encode");

        let hashbrown = derive_symbol_with_context(
            &tag(
                "is_bucket_full",
                "mod.rs",
                Some("<hashbrown::raw::RawTableInner>"),
                Some(2687),
            ),
            &context,
        );
        assert_eq!(hashbrown.component, "hashbrown");

        let serde = derive_symbol_with_context(
            &tag(
                "deserialize_option",
                "de.rs",
                Some("<&mut serde_json::de::Deserializer<R> as serde_core::de::Deserializer>"),
                Some(1),
            ),
            &context,
        );
        assert_eq!(serde.component, "serde_json");
    }

    #[test]
    fn flat_file_uses_root_container() {
        let sym = derive_symbol(&tag("main", "main.py", None, Some(1)));
        assert_eq!(sym.system, "repo");
        assert_eq!(sym.container, "core");
        assert_eq!(sym.component, "main");
        assert_eq!(sym.component_id, "repo:core:main");
        assert_eq!(sym.id, "repo:core:main::main");
    }

    #[test]
    fn one_directory_uses_root_container() {
        let sym = derive_symbol(&tag("main", "src/main.py", None, Some(1)));
        assert_eq!(sym.container, "core");
        assert_eq!(sym.component, "main");
        assert_eq!(sym.id, "repo:core:main::main");
    }

    #[test]
    fn base_and_target_derive_stable_ids() {
        let base = derive_symbol_with_context(
            &tag("handler", "src/handlers/query.rs", None, Some(4)),
            &repo_context(),
        );
        let target = derive_symbol_with_context(
            &tag("handler", "src/handlers/query.rs", None, Some(9)),
            &repo_context(),
        );
        assert_eq!(base.id, target.id);
    }

    #[test]
    fn sanitizes_segments_in_ids() {
        let sym = derive_symbol(&tag("do work", "my src/api-x/my:comp.py", None, Some(1)));
        assert_eq!(sym.system, "repo");
        assert_eq!(sym.container, "my_src");
        assert_eq!(sym.component, "my_comp");
        assert_eq!(sym.id, "repo:my_src:my_comp::do_work");
    }

    #[test]
    fn classifies_test_and_bench_files() {
        assert!(is_test_symbol("tests/gauntlet_merkle.rs", None));
        assert!(is_test_symbol("src/api/orders/test_orders.py", None));
        assert!(is_test_symbol("src/state.rs", Some("AppState::tests")));
        assert!(is_test_symbol("benches/throughput.rs", None));
        assert!(!is_test_symbol("src/handlers/query.rs", Some("query")));
        assert!(!is_test_symbol("src/source_trust.rs", None));
    }

    #[test]
    fn resolves_qualified_and_unqualified_frames() {
        let index = SymbolIndex::from_tags(&[
            tag(
                "create_order",
                "src/api/orders/service.py",
                Some("OrderService"),
                Some(3),
            ),
            tag("verify", "src/api/auth/auth.py", None, Some(2)),
        ]);
        let qualified = index.resolve_frame("OrderService::create_order").unwrap();
        assert_eq!(qualified.name, "create_order");
        let dotted = index.resolve_frame("OrderService.create_order()").unwrap();
        assert_eq!(dotted.id, qualified.id);
        let unqualified = index.resolve_frame("create_order()").unwrap();
        assert_eq!(unqualified.id, qualified.id);
        assert_eq!(index.resolve_frame("verify").unwrap().name, "verify");
        assert!(index.resolve_frame("missing_frame").is_none());
    }

    #[test]
    fn ambiguous_frames_are_dropped() {
        let index = SymbolIndex::from_tags(&[
            tag("run", "src/a/one.py", None, Some(1)),
            tag("run", "src/b/two.py", None, Some(1)),
        ]);
        assert!(index.resolve_frame("run").is_none());
    }

    #[test]
    fn qualified_lookup_does_not_fall_back_when_ambiguous() {
        let index = SymbolIndex::from_tags(&[
            tag("run", "src/a/one.py", Some("Engine"), Some(1)),
            tag("run", "src/b/two.py", Some("Engine"), Some(1)),
        ]);
        assert_eq!(index.len(), 2);
        assert!(index.resolve_frame("Engine::run").is_none());
        assert!(index.resolve_frame("crate::Engine::run").is_none());
    }

    #[test]
    fn duplicate_ids_across_files_get_file_suffix() {
        let index = SymbolIndex::from_tags(&[
            tag(
                "flush",
                "src/wal/darwin_fallback.rs",
                Some("WalSubmitter"),
                Some(262),
            ),
            tag(
                "flush",
                "src/wal/linux_uring.rs",
                Some("WalSubmitter"),
                Some(183),
            ),
        ]);
        assert_eq!(index.len(), 2);
        let a = index
            .resolve_frame("app_core::wal::darwin_fallback::WalSubmitter::flush::h5908f579e9f02cae")
            .unwrap();
        assert_eq!(a.file, "src/wal/darwin_fallback.rs");
        assert!(a.id.ends_with("@src_wal_darwin_fallback.rs"));
        let b = index
            .resolve_frame("app_core::wal::linux_uring::WalSubmitter::flush")
            .unwrap();
        assert_eq!(b.file, "src/wal/linux_uring.rs");
        assert!(b.id.ends_with("@src_wal_linux_uring.rs"));
    }

    #[test]
    fn resolves_legacy_closures_and_disambiguates_by_module_path() {
        let index = SymbolIndex::from_tags(&[
            tag(
                "start_encoder_thread",
                "src/harmonic_router.rs",
                Some("HarmonicRouter"),
                Some(10),
            ),
            tag(
                "flush",
                "src/wal/darwin_fallback.rs",
                Some("WalSubmitter"),
                Some(262),
            ),
            tag(
                "flush",
                "src/wal/linux_uring.rs",
                Some("WalSubmitter"),
                Some(183),
            ),
        ]);
        let sym = index
            .resolve_frame("app_core::harmonic_router::HarmonicRouter::start_encoder_thread::_$u7b$$u7b$closure$u7d$$u7d$::h83758f912dbb67e5")
            .unwrap();
        assert_eq!(sym.name, "start_encoder_thread");
        let sym = index
            .resolve_frame("app_core::wal::darwin_fallback::WalSubmitter::flush::h5908f579e9f02cae")
            .unwrap();
        assert_eq!(sym.file, "src/wal/darwin_fallback.rs");
        let sym = index
            .resolve_frame("app_core::wal::linux_uring::WalSubmitter::flush::h1234567890abcdef")
            .unwrap();
        assert_eq!(sym.file, "src/wal/linux_uring.rs");
        assert!(index
            .resolve_frame("app_core::wal::unknown::WalSubmitter::flush")
            .is_none());
    }

    #[test]
    fn resolves_runtime_paths_hashes_and_closures() {
        let index = SymbolIndex::from_tags(&[
            tag(
                "create_order",
                "src/api/orders/service.py",
                Some("OrderService"),
                Some(3),
            ),
            tag("verify", "src/api/auth/auth.py", None, Some(2)),
            tag(
                "run_job",
                "src/worker/jobs/jobs.py",
                Some("JobRunner"),
                Some(5),
            ),
        ]);
        let sym = index
            .resolve_frame("app_core::orders::OrderService::create_order::h0123456789abcdef")
            .unwrap();
        assert_eq!(sym.name, "create_order");
        assert_eq!(sym.id, "repo:core:OrderService::OrderService__create_order");
        let sym = index.resolve_frame("app_core::auth::verify").unwrap();
        assert_eq!(sym.name, "verify");
        let sym = index
            .resolve_frame("app_core::jobs::JobRunner::run_job::{{closure}}::hfedcba9876543210")
            .unwrap();
        assert_eq!(sym.name, "run_job");
        assert!(index.resolve_frame("app_core::auth::missing").is_none());
    }
}
