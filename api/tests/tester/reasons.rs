//! The reason text over many random forecasts: no placeholders, odd numbers or empty claims.

use std::collections::BTreeMap;

use shovelormelt_api::engine::assess;

use crate::common::*;

#[test]
fn reasons_read_like_sentences() {
    let mut odd: BTreeMap<&str, Vec<String>> = BTreeMap::new();
    let mut lens = (usize::MAX, 0usize);
    for seed in 0..2000u64 {
        let v = assess(&random(70_000 + seed), now());
        let r = &v.reason;
        lens = (lens.0.min(r.len()), lens.1.max(r.len()));
        let checks: [(&str, bool); 12] = [
            ("NaN/inf", r.contains("NaN") || r.contains("inf")),
            ("0 cm", r.contains(" 0 cm") || r.contains("0.0 cm")),
            (
                "0% more",
                r.contains(" 0% ") || r.contains(" 1.0×") || r.contains(" 0.0×"),
            ),
            ("negative", r.contains("-0") && !r.contains("°C")),
            ("double space", r.contains("  ")),
            ("space before punct", r.contains(" .") || r.contains(" ,")),
            ("no end punct", !r.ends_with('.')),
            (
                "not capitalised",
                !r.chars()
                    .next()
                    .is_some_and(|c| c.is_uppercase() || c.is_ascii_digit()),
            ),
            ("0 min", r.contains(" 0 min")),
            (
                "repeated word",
                r.split_whitespace()
                    .zip(r.split_whitespace().skip(1))
                    .any(|(a, b)| a == b && a.chars().all(char::is_alphabetic)),
            ),
            ("{ or }", r.contains('{') || r.contains('}')),
            (
                "empty plan with shovel",
                v.plan.is_empty() && r.to_lowercase().starts_with("shovel"),
            ),
        ];
        for (name, hit) in checks {
            if hit {
                odd.entry(name)
                    .or_default()
                    .push(format!("seed {}: {r}", 70_000 + seed));
            }
        }
    }
    eprintln!("reason length range {:?}", lens);
    for (k, v) in &odd {
        eprintln!(
            "ODD {k}: {} cases, e.g. {:?}",
            v.len(),
            &v[..v.len().min(2)]
        );
    }
    assert!(
        odd.is_empty(),
        "{:#?}",
        odd.iter().map(|(k, v)| (k, v.len())).collect::<Vec<_>>()
    );
}
