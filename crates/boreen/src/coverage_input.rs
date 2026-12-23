use crate::util::{normalize_path, Side};
use anyhow::{anyhow, Result};
use std::collections::BTreeMap;

/// Parsed coverage records for one source file.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct FileCoverage {
    /// Executable line number -> hit count.
    pub lines: BTreeMap<u32, u64>,
    /// Function name -> hit count.
    pub functions: BTreeMap<String, u64>,
}

/// Parsed LCOV tracefile keyed by normalized source path.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct CoverageReport {
    pub files: BTreeMap<String, FileCoverage>,
}

fn line_error(side: Side, label: &str, line_no: usize, detail: impl Into<String>) -> anyhow::Error {
    anyhow!(
        "{side} coverage '{label}' line {line_no}: {}",
        detail.into()
    )
}

fn parse_u64(value: &str, side: Side, label: &str, line_no: usize, field: &str) -> Result<u64> {
    value.trim().parse::<u64>().map_err(|_| {
        line_error(
            side,
            label,
            line_no,
            format!("invalid {field} value '{value}'"),
        )
    })
}

/// Parse LCOV `.info` text into per-file records.
///
/// Recognized records are `SF`, `DA`, `FN`, `FNDA`, `LF`, `LH`, `FNF`, `FNH`,
/// and `end_of_record`; unknown records and blank lines are ignored. Duplicate
/// `SF` blocks for the same normalized path merge their line/function records.
/// Malformed known records return an error naming the side, file label, and
/// 1-based line number.
pub fn parse_lcov(text: &str, side: Side, label: &str) -> Result<CoverageReport> {
    let mut report = CoverageReport::default();
    let mut current_file: Option<String> = None;

    fn current_entry<'a>(
        report: &'a mut CoverageReport,
        current_file: Option<&String>,
        record: &str,
        side: Side,
        label: &str,
        line_no: usize,
    ) -> Result<&'a mut FileCoverage> {
        let key = current_file.ok_or_else(|| {
            line_error(
                side,
                label,
                line_no,
                format!("{record} record before any SF record"),
            )
        })?;
        Ok(report
            .files
            .get_mut(key)
            .expect("SF record inserts file entry"))
    }

    for (idx, raw_line) in text.lines().enumerate() {
        let line_no = idx + 1;
        let line = raw_line.trim();
        if line.is_empty() {
            continue;
        }
        if line == "end_of_record" {
            current_file = None;
            continue;
        }
        let Some((key, value)) = line.split_once(':') else {
            // Unknown record without a payload: ignore.
            continue;
        };
        match key {
            "SF" => {
                let path = value.trim();
                if path.is_empty() {
                    return Err(line_error(
                        side,
                        label,
                        line_no,
                        "SF record has an empty path",
                    ));
                }
                let normalized = normalize_path(path);
                if normalized.is_empty() {
                    return Err(line_error(
                        side,
                        label,
                        line_no,
                        "SF record has an empty path",
                    ));
                }
                report.files.entry(normalized.clone()).or_default();
                current_file = Some(normalized);
            }
            "DA" => {
                let mut parts = value.split(',');
                let line_raw = parts.next().unwrap_or("");
                let Some(hits_raw) = parts.next() else {
                    return Err(line_error(
                        side,
                        label,
                        line_no,
                        format!("malformed DA record '{value}'"),
                    ));
                };
                let third = parts.next();
                let fourth = parts.next();
                if third.is_some() && fourth.is_some() {
                    return Err(line_error(
                        side,
                        label,
                        line_no,
                        format!("malformed DA record '{value}'"),
                    ));
                }
                let line_number = parse_u64(line_raw, side, label, line_no, "DA line")?;
                if line_number == 0 || line_number > u32::MAX as u64 {
                    return Err(line_error(
                        side,
                        label,
                        line_no,
                        format!("invalid DA line number '{line_raw}'"),
                    ));
                }
                let hits = parse_u64(hits_raw, side, label, line_no, "DA hits")?;
                let entry = current_entry(
                    &mut report,
                    current_file.as_ref(),
                    "DA",
                    side,
                    label,
                    line_no,
                )?;
                let hit_entry = entry.lines.entry(line_number as u32).or_insert(0);
                *hit_entry = hit_entry.saturating_add(hits);
            }
            "FN" => {
                let mut parts = value.split(',');
                let start_raw = parts.next().unwrap_or("");
                let Some(second) = parts.next() else {
                    return Err(line_error(
                        side,
                        label,
                        line_no,
                        format!("malformed FN record '{value}'"),
                    ));
                };
                let third = parts.next();
                if parts.next().is_some() {
                    return Err(line_error(
                        side,
                        label,
                        line_no,
                        format!("malformed FN record '{value}'"),
                    ));
                }
                let start = parse_u64(start_raw, side, label, line_no, "FN line")?;
                if start == 0 || start > u32::MAX as u64 {
                    return Err(line_error(
                        side,
                        label,
                        line_no,
                        format!("invalid FN line number '{start_raw}'"),
                    ));
                }
                let (name_raw, end_raw) = match third {
                    Some(name) => (name, Some(second)),
                    None => (second, None),
                };
                if let Some(end_raw) = end_raw {
                    let end = parse_u64(end_raw, side, label, line_no, "FN end line")?;
                    if end == 0 || end > u32::MAX as u64 {
                        return Err(line_error(
                            side,
                            label,
                            line_no,
                            format!("invalid FN end line number '{end_raw}'"),
                        ));
                    }
                }
                let name = name_raw.trim();
                if name.is_empty() {
                    return Err(line_error(
                        side,
                        label,
                        line_no,
                        "FN record has an empty name",
                    ));
                }
                let entry = current_entry(
                    &mut report,
                    current_file.as_ref(),
                    "FN",
                    side,
                    label,
                    line_no,
                )?;
                entry.functions.entry(name.to_string()).or_insert(0);
            }
            "FNDA" => {
                let Some((hits_raw, name_raw)) = value.split_once(',') else {
                    return Err(line_error(
                        side,
                        label,
                        line_no,
                        format!("malformed FNDA record '{value}'"),
                    ));
                };
                if name_raw.contains(',') {
                    return Err(line_error(
                        side,
                        label,
                        line_no,
                        format!("malformed FNDA record '{value}'"),
                    ));
                }
                let hits = parse_u64(hits_raw, side, label, line_no, "FNDA hits")?;
                let name = name_raw.trim();
                if name.is_empty() {
                    return Err(line_error(
                        side,
                        label,
                        line_no,
                        "FNDA record has an empty name",
                    ));
                }
                let entry = current_entry(
                    &mut report,
                    current_file.as_ref(),
                    "FNDA",
                    side,
                    label,
                    line_no,
                )?;
                let hit_entry = entry.functions.entry(name.to_string()).or_insert(0);
                *hit_entry = hit_entry.saturating_add(hits);
            }
            "LF" | "LH" | "FNF" | "FNH" => {
                let _value = parse_u64(value, side, label, line_no, key)?;
                let _entry = current_entry(
                    &mut report,
                    current_file.as_ref(),
                    key,
                    side,
                    label,
                    line_no,
                )?;
            }
            _ => {
                // Unknown record types are intentionally ignored.
            }
        }
    }

    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_valid_records_and_ignores_unknown_lines() {
        let text = "\
TN:orders
SF:./src/api/orders/orders.py
FN:3,create_order
FNDA:4,create_order
DA:3,4
DA:4,0,abcdef
LF:2
LH:1
FNF:1
FNH:1
BRDA:3,0,0,1
some unknown line
end_of_record

SF:src/api/auth/auth.py
DA:8,2
end_of_record
";
        let report = parse_lcov(text, Side::Target, "target.info").unwrap();
        let orders = &report.files["src/api/orders/orders.py"];
        assert_eq!(orders.lines.get(&3), Some(&4));
        assert_eq!(orders.lines.get(&4), Some(&0));
        assert_eq!(orders.functions.get("create_order"), Some(&4));
        let auth = &report.files["src/api/auth/auth.py"];
        assert_eq!(auth.lines.get(&8), Some(&2));
    }

    #[test]
    fn duplicate_sf_blocks_merge_deterministically() {
        let text = "\
SF:src/orders.py
DA:3,1
FN:3,create_order
FNDA:1,create_order
end_of_record
SF:./src/orders.py
DA:3,2
DA:4,0
FN:3,create_order
FNDA:2,create_order
end_of_record
";
        let report = parse_lcov(text, Side::Base, "base.info").unwrap();
        assert_eq!(report.files.len(), 1);
        let file = &report.files["src/orders.py"];
        assert_eq!(file.lines.get(&3), Some(&3));
        assert_eq!(file.lines.get(&4), Some(&0));
        assert_eq!(file.functions.get("create_order"), Some(&3));
    }

    #[test]
    fn malformed_da_errors_with_side_label_and_line() {
        let text = "SF:src/orders.py\nDA:not-a-line,4\nend_of_record\n";
        let err = parse_lcov(text, Side::Target, "target.info").unwrap_err();
        let msg = format!("{err:#}");
        assert!(
            msg.contains("target coverage 'target.info' line 2"),
            "{msg}"
        );
        assert!(msg.contains("DA"), "{msg}");
    }

    #[test]
    fn malformed_fn_and_fnda_error_with_location() {
        let fn_err =
            parse_lcov("SF:a.py\nFN:not-a-line,name\n", Side::Base, "base.info").unwrap_err();
        let fn_msg = format!("{fn_err:#}");
        assert!(
            fn_msg.contains("base coverage 'base.info' line 2"),
            "{fn_msg}"
        );

        let fnda_text = "SF:a.py\nDA:1,1\nDA:2,1\nDA:3,1\nFNDA:abc,create_order\n";
        let fnda_err = parse_lcov(fnda_text, Side::Base, "base.info").unwrap_err();
        let fnda_msg = format!("{fnda_err:#}");
        assert!(
            fnda_msg.contains("base coverage 'base.info' line 5"),
            "{fnda_msg}"
        );
        assert!(fnda_msg.contains("FNDA"), "{fnda_msg}");
    }

    #[test]
    fn malformed_count_records_and_records_before_sf_error() {
        let lf_err = parse_lcov("SF:a.py\nLF:nope\n", Side::Base, "base.info").unwrap_err();
        assert!(format!("{lf_err:#}").contains("line 2"));
        let before = parse_lcov("DA:1,1\n", Side::Target, "target.info").unwrap_err();
        let msg = format!("{before:#}");
        assert!(
            msg.contains("target coverage 'target.info' line 1"),
            "{msg}"
        );
    }
}
