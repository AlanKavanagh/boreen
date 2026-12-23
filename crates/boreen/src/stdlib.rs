use crate::adapters::Frame;
use crate::layers::{C4Symbol, SymbolIndex};
use crate::profile_input::ResolvedSample;
use std::collections::{BTreeMap, HashMap};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct StdlibLibrary {
    pub key: &'static str,
    pub label: &'static str,
}

pub const RUST_STD: StdlibLibrary = StdlibLibrary {
    key: "rust_std",
    label: "Rust std",
};

pub const RUST_CORE: StdlibLibrary = StdlibLibrary {
    key: "rust_core",
    label: "Rust core",
};

pub const RUST_ALLOC: StdlibLibrary = StdlibLibrary {
    key: "rust_alloc",
    label: "Rust alloc",
};

pub const RUST_PROC_MACRO: StdlibLibrary = StdlibLibrary {
    key: "rust_proc_macro",
    label: "Rust proc_macro",
};

const NAME_PREFIXES: [(&str, StdlibLibrary); 4] = [
    ("std::", RUST_STD),
    ("core::", RUST_CORE),
    ("alloc::", RUST_ALLOC),
    ("proc_macro::", RUST_PROC_MACRO),
];

const FILE_MARKERS: [(&str, StdlibLibrary); 4] = [
    ("library/std/src/", RUST_STD),
    ("library/core/src/", RUST_CORE),
    ("library/alloc/src/", RUST_ALLOC),
    ("library/proc_macro/src/", RUST_PROC_MACRO),
];

pub fn classify_parts(qualified_name: Option<&str>, file: Option<&str>) -> Option<StdlibLibrary> {
    if let Some(name) = qualified_name {
        let name = name.trim();
        for (prefix, library) in NAME_PREFIXES {
            if name.starts_with(prefix) {
                return Some(library);
            }
        }
    }
    if let Some(file) = file {
        let normalized = file.trim().replace('\\', "/");
        for (marker, library) in FILE_MARKERS {
            let with_leading_slash = format!("/{marker}");
            if normalized.starts_with(marker)
                || normalized.starts_with(&with_leading_slash)
                || normalized.contains(&with_leading_slash)
            {
                return Some(library);
            }
        }
    }
    None
}

pub fn classify_frame(frame: &Frame) -> Option<StdlibLibrary> {
    let file = frame.file.as_deref();
    if let Some(qualified) = frame.qualified_name.as_deref() {
        if let Some(library) = classify_parts(Some(qualified), file) {
            return Some(library);
        }
    }
    if let Some(scope) = frame.scope.as_deref() {
        let qualified = format!("{scope}::{}", frame.name);
        if let Some(library) = classify_parts(Some(&qualified), file) {
            return Some(library);
        }
    }
    classify_parts(Some(&frame.name), file)
}

pub fn synthetic_symbol(library: StdlibLibrary, system: &str) -> C4Symbol {
    let system = system.to_string();
    let component_id = format!("{system}:stdlib:{}", library.key);
    C4Symbol {
        id: format!("{component_id}::{}", library.key),
        component_id,
        system,
        container: "stdlib".to_string(),
        component: library.key.to_string(),
        name: library.key.to_string(),
        qualified_name: library.key.to_string(),
        scope: None,
        file: format!("stdlib/{}", library.key),
        line: None,
        kind: Some("stdlib".to_string()),
        signature: None,
        is_test: false,
        stdlib: Some(library),
    }
}

pub struct StdlibCollapse {
    pub samples: Vec<ResolvedSample>,
    pub index: SymbolIndex,
}

pub fn collapse_stdlib_samples(
    samples: &[ResolvedSample],
    index: &SymbolIndex,
) -> Option<StdlibCollapse> {
    let mut synthetic: BTreeMap<(String, &'static str), C4Symbol> = BTreeMap::new();
    let mut raw_to_synthetic: HashMap<String, String> = HashMap::new();
    for sym in index.symbols() {
        let Some(library) = sym.stdlib else {
            continue;
        };
        let key = (sym.system.clone(), library.key);
        let synth = synthetic
            .entry(key)
            .or_insert_with(|| synthetic_symbol(library, &sym.system));
        raw_to_synthetic.insert(sym.id.clone(), synth.id.clone());
    }
    if synthetic.is_empty() {
        return None;
    }

    let mut symbols: Vec<C4Symbol> = index
        .symbols()
        .filter(|sym| sym.stdlib.is_none())
        .cloned()
        .collect();
    symbols.extend(synthetic.into_values());
    let index = SymbolIndex::from_symbols(symbols);

    let samples = samples
        .iter()
        .map(|sample| ResolvedSample {
            symbol_ids: sample
                .symbol_ids
                .iter()
                .map(|id| {
                    raw_to_synthetic
                        .get(id)
                        .cloned()
                        .unwrap_or_else(|| id.clone())
                })
                .collect(),
            frame_count: sample.frame_count,
            weight: sample.weight,
        })
        .collect();

    Some(StdlibCollapse { samples, index })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ctags_input::CtagsTag;

    fn tag(name: &str, path: &str) -> CtagsTag {
        CtagsTag {
            name: name.to_string(),
            path: path.to_string(),
            line: Some(10),
            kind: Some("function".to_string()),
            scope: None,
            signature: None,
        }
    }

    #[test]
    fn classifies_rust_library_name_prefixes() {
        assert_eq!(classify_parts(Some("std::fs::read"), None), Some(RUST_STD));
        assert_eq!(
            classify_parts(Some("core::fmt::write"), None),
            Some(RUST_CORE)
        );
        assert_eq!(
            classify_parts(Some("alloc::vec::Vec::push"), None),
            Some(RUST_ALLOC)
        );
        assert_eq!(
            classify_parts(Some("proc_macro::TokenStream"), None),
            Some(RUST_PROC_MACRO)
        );
        assert_eq!(classify_parts(Some("serde_json::Value"), None), None);
        assert_eq!(classify_parts(Some("app::std::compat"), None), None);
        assert_eq!(
            classify_frame(&Frame::named("std::fs::read")),
            Some(RUST_STD)
        );
    }

    #[test]
    fn classifies_rust_library_file_markers_with_normalization() {
        assert_eq!(
            classify_parts(
                None,
                Some("/home/u/.rustup/toolchains/stable/library/std/src/fs.rs")
            ),
            Some(RUST_STD)
        );
        assert_eq!(
            classify_parts(None, Some("C:\\rustc\\library\\core\\src\\fmt.rs")),
            Some(RUST_CORE)
        );
        assert_eq!(
            classify_parts(None, Some("library/alloc/src/lib.rs")),
            Some(RUST_ALLOC)
        );
        assert_eq!(
            classify_parts(None, Some("/library/proc_macro/src/lib.rs")),
            Some(RUST_PROC_MACRO)
        );
        assert_eq!(classify_parts(None, Some("src/std/fs.rs")), None);
        let frame = Frame {
            name: "read".to_string(),
            qualified_name: None,
            scope: None,
            file: Some("/toolchain/library/std/src/fs.rs".to_string()),
            line: None,
            kind: None,
            signature: None,
            is_test: None,
        };
        assert_eq!(classify_frame(&frame), Some(RUST_STD));
    }

    #[test]
    fn builds_synthetic_symbol_and_keeps_raw_index_metadata() {
        let sym = synthetic_symbol(RUST_STD, "acme");
        assert_eq!(sym.id, "acme:stdlib:rust_std::rust_std");
        assert_eq!(sym.component_id, "acme:stdlib:rust_std");
        assert_eq!(sym.system, "acme");
        assert_eq!(sym.container, "stdlib");
        assert_eq!(sym.component, "rust_std");
        assert_eq!(sym.name, "rust_std");
        assert_eq!(sym.qualified_name, "rust_std");
        assert_eq!(sym.scope, None);
        assert_eq!(sym.file, "stdlib/rust_std");
        assert_eq!(sym.line, None);
        assert_eq!(sym.kind.as_deref(), Some("stdlib"));
        assert_eq!(sym.signature, None);
        assert!(!sym.is_test);
        assert_eq!(sym.stdlib, Some(RUST_STD));

        let raw = SymbolIndex::from_tags(&[
            tag("read", "/toolchain/library/std/src/fs.rs"),
            tag("create_order", "src/orders.rs"),
        ]);
        let samples = vec![ResolvedSample {
            symbol_ids: raw.symbols().map(|s| s.id.clone()).collect(),
            frame_count: 3,
            weight: 7,
        }];
        let collapsed = collapse_stdlib_samples(&samples, &raw).expect("stdlib collapse");
        assert_eq!(collapsed.samples.len(), 1);
        assert_eq!(collapsed.samples[0].frame_count, 3);
        assert_eq!(collapsed.samples[0].weight, 7);
        assert_eq!(collapsed.samples[0].symbol_ids.len(), 2);
        let synthetic_id = "repo:stdlib:rust_std::rust_std";
        assert!(collapsed.samples[0]
            .symbol_ids
            .contains(&synthetic_id.to_string()));
        assert!(collapsed.index.get(synthetic_id).is_some());
        assert_eq!(collapsed.index.len(), 2);
        assert_eq!(
            collapsed.index.get(&synthetic_id).unwrap().stdlib,
            Some(RUST_STD)
        );
        assert_eq!(raw.len(), 2, "original index retains raw metadata");
    }

    #[test]
    fn collapse_returns_none_without_stdlib_symbols() {
        let raw = SymbolIndex::from_tags(&[tag("create_order", "src/orders.rs")]);
        let samples = vec![ResolvedSample {
            symbol_ids: vec![raw.symbols().next().unwrap().id.clone()],
            frame_count: 1,
            weight: 3,
        }];
        assert!(collapse_stdlib_samples(&samples, &raw).is_none());
    }
}
