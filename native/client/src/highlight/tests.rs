use std::time::Instant;

use serde_json::Value;

use super::*;

/// Made by vectors/highlight.mjs. `VOICAW_HIGHLIGHT` may say where there's more to compare.
const VECTORS: &str = include_str!("../../../vectors/data/highlight.json");

#[test]
fn code_is_coloured_as_in_todays_app() {
    let more = std::env::var("VOICAW_HIGHLIGHT").ok();
    let more = more.map(|file| std::fs::read_to_string(file).unwrap());
    let vectors: Value = serde_json::from_str(more.as_deref().unwrap_or(VECTORS)).unwrap();
    let paths = vectors["paths"].as_array().unwrap();
    let (mut wrong, mut slowest) = (Vec::new(), (0, String::new()));
    let cases = vectors["cases"].as_array().unwrap();
    for case in cases {
        let (name, code) = (case[0].as_str().unwrap(), case[1].as_str().unwrap());
        let start = Instant::now();
        let ours = highlight(name, code);
        slowest = slowest.max((start.elapsed().as_millis(), name.to_string()));
        let theirs = case[2].as_array().map(|runs| {
            // Without the line's end that's not shown, or one that was made up.
            let mut rest = code.chars();
            let mut runs: Vec<_> = runs
                .iter()
                .map(|run| {
                    let count = run[0].as_u64().unwrap() as usize;
                    let path = paths[run[1].as_u64().unwrap() as usize].as_str().unwrap();
                    (rest.by_ref().take(count).collect::<String>(), path)
                })
                .collect();
            runs.retain(|run| !run.0.is_empty());
            runs
        });
        let ours: Option<Vec<_>> =
            ours.map(|runs| runs.into_iter().map(|it| (it.text, it.scopes.join(" "))).collect());
        let ours = ours.unwrap_or_default();
        let theirs = theirs.unwrap_or_default();
        let same = |(a, b): (&(String, String), &(String, &str))| a.0 == b.0 && a.1 == b.1;
        if ours.len() != theirs.len() || !ours.iter().zip(&theirs).all(same) {
            let at = ours.iter().zip(&theirs).position(|pair| !same(pair)).unwrap_or(0);
            let near = |count: usize| at.saturating_sub(2)..(at + 3).min(count);
            let ours = &ours[near(ours.len()).start.min(ours.len())..near(ours.len()).end];
            let theirs =
                &theirs[near(theirs.len()).start.min(theirs.len())..near(theirs.len()).end];
            wrong.push(format!("{name}: {ours:?}\n  not {theirs:?}"));
        }
    }
    let (count, all) = (wrong.len(), cases.len());
    wrong.truncate(25);
    assert!(wrong.is_empty(), "{count} of {all} wrong, {slowest:?}\n{}", wrong.join("\n"));
}
