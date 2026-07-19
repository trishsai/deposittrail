//! Column mapping suggestion and templates. Owner: package A.

use std::collections::BTreeSet;

use crate::api::types::{ColumnAlternative, ColumnAssignment, FieldMapping, SourceKind};
use crate::ingest::profiles::{FieldType, TargetField, fields, norm_header};

/// How well one header names one field, in parts per million.
fn header_score(field: &TargetField, header: &str, raw: &str) -> i64 {
    let normalised = header;
    if let Some(i) = field.synonyms.iter().position(|s| *s == normalised) {
        // The current name beats older names; earlier alternatives beat later ones.
        return if i == 0 { 1_000_000 } else { 900_000 - (i as i64) * 5_000 };
    }
    let squashed: String = normalised.split(' ').collect();
    if squashed.len() > 2
        && field.synonyms.iter().any(|s| s.split(' ').collect::<String>() == squashed)
    {
        return 800_000;
    }
    // Close spellings, such as a plural or a typo. Never for very short names.
    let close = field
        .synonyms
        .iter()
        .filter(|s| s.len() > 5 && raw.len() > 5)
        .any(|s| close_words(s, normalised));
    if close { 600_000 } else { 0 }
}

/// Word by word, so "transaction date" is never close to "transaction amount".
fn close_words(a: &str, b: &str) -> bool {
    let (a, b): (Vec<&str>, Vec<&str>) = (a.split(' ').collect(), b.split(' ').collect());
    a.len() == b.len()
        && a.iter().zip(&b).all(|(x, y)| x == y || strsim::jaro_winkler(x, y) >= 0.93)
}

/// `2026-12-19` and `12/19/2026` are digits and separators too, but never an amount.
fn looks_like_date(s: &str) -> bool {
    let parts: Vec<&str> = s.split(['-', '/', '.']).collect();
    parts.len() == 3
        && parts.iter().all(|p| (1..=4).contains(&p.len()) && p.chars().all(|c| c.is_ascii_digit()))
        && (parts[0].len() == 4 || (parts[0].len() <= 2 && parts[1].len() <= 2))
        && !(s.contains('.') && parts[2].len() == 3)
}

fn content_fits(ty: FieldType, samples: &[&str]) -> bool {
    let filled: Vec<&&str> = samples.iter().filter(|s| !s.is_empty()).collect();
    if filled.is_empty() {
        return true;
    }
    match ty {
        FieldType::Text => true,
        FieldType::Date => filled.iter().all(|s| s.chars().any(|c| c.is_ascii_digit())),
        FieldType::Money | FieldType::Micro => filled.iter().all(|s| {
            s.chars().any(|c| c.is_ascii_digit())
                && !looks_like_date(s)
                && s.chars().filter(|c| c.is_alphabetic()).count() <= 4
        }),
    }
}

/// Suggest a column for each target field, with confidence and alternatives. A column is used
/// by at most one field; the strongest claim wins.
pub fn suggest(
    kind: SourceKind,
    columns: &[String],
    sample_rows: &[Vec<String>],
) -> Vec<FieldMapping> {
    let defs = fields(kind);
    let headers: Vec<String> = columns.iter().map(|c| norm_header(c)).collect();
    let samples = |i: usize| -> Vec<&str> {
        sample_rows.iter().filter_map(|r| r.get(i)).map(String::as_str).collect()
    };
    let mut claims: Vec<(i64, usize, usize)> = Vec::new();
    for (f, def) in defs.iter().enumerate() {
        for (c, header) in headers.iter().enumerate() {
            let mut score = header_score(def, header, header);
            if score > 0 && !content_fits(def.ty, &samples(c)) {
                score /= 3;
            }
            if score > 0 {
                claims.push((score, f, c));
            }
        }
    }
    claims.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)).then(a.2.cmp(&b.2)));
    let mut chosen: Vec<Option<(usize, i64)>> = vec![None; defs.len()];
    let mut used = BTreeSet::new();
    for &(score, f, c) in &claims {
        if chosen[f].is_none() && used.insert(c) {
            chosen[f] = Some((c, score));
        }
    }
    defs.iter()
        .enumerate()
        .map(|(f, def)| FieldMapping {
            field: def.name.into(),
            label: def.label.into(),
            help: def.help.into(),
            required: def.required,
            column: chosen[f].map(|(c, _)| columns[c].clone()),
            confidence_ppm: chosen[f].map_or(0, |(_, s)| s),
            alternatives: claims
                .iter()
                .filter(|(_, cf, c)| *cf == f && chosen[f].is_none_or(|(x, _)| x != *c))
                .map(|&(s, _, c)| ColumnAlternative {
                    column: columns[c].clone(),
                    confidence_ppm: s,
                })
                .collect(),
        })
        .collect()
}

/// Order-independent description of a header row, used to recognise the same export again.
pub fn signature(columns: &[String]) -> String {
    let set: BTreeSet<String> =
        columns.iter().map(|c| norm_header(c)).filter(|c| !c.is_empty()).collect();
    set.into_iter().collect::<Vec<_>>().join("|")
}

/// How alike two signatures are (shared headers over all headers), in parts per million.
pub fn similarity(a: &str, b: &str) -> i64 {
    let a: BTreeSet<&str> = a.split('|').collect();
    let b: BTreeSet<&str> = b.split('|').collect();
    let union = a.union(&b).count() as i64;
    if union == 0 { 0 } else { a.intersection(&b).count() as i64 * 1_000_000 / union }
}

/// Re-point a saved mapping at today's header spellings. `None` if a required column is gone.
pub fn apply_template(
    kind: SourceKind,
    saved: &[ColumnAssignment],
    columns: &[String],
) -> Option<Vec<(String, Option<String>)>> {
    let mut out = Vec::new();
    for assignment in saved {
        let column = match &assignment.column {
            Some(wanted) => {
                let wanted = norm_header(wanted);
                let found = columns.iter().find(|c| norm_header(c) == wanted).cloned();
                let required =
                    fields(kind).iter().any(|f| f.name == assignment.field && f.required);
                if found.is_none() && required {
                    return None;
                }
                found
            }
            None => None,
        };
        out.push((assignment.field.clone(), column));
    }
    Some(out)
}
