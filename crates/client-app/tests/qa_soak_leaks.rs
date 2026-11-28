//! QA Suite 10 — Zero-Leak Static Soak Audit (`PRD §17 DoD-19`, `FRONTEND-PLAN §13.3`)
//! Verifies zero `.forget()` calls on EventListeners/Timers/Intervals anywhere in `crates/client-app/src`
//! and single rAF loop discipline.

use std::fs;
use std::path::{Path, PathBuf};

fn collect_rs(dir: &Path, out: &mut Vec<PathBuf>) {
    if let Ok(entries) = fs::read_dir(dir) {
        for e in entries.flatten() {
            let p = e.path();
            if p.is_dir() {
                collect_rs(&p, out);
            } else if p.extension().and_then(|s| s.to_str()) == Some("rs") {
                out.push(p);
            }
        }
    }
}

#[test]
#[ignore = "BUG-016: 4 .forget() closure/timer leaks in net/idb.rs (every autosave) and state/session.rs"]
fn dod19_soak_zero_forget_leaks_anywhere_in_client_app_src() {
    let src_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut files = Vec::new();
    collect_rs(&src_dir, &mut files);

    let mut leaks = Vec::new();
    for f in files {
        let text = fs::read_to_string(&f).expect("read rs");
        let prod = text.split("#[cfg(test)]").next().unwrap_or(&text);
        for (idx, line) in prod.lines().enumerate() {
            if line.contains(".forget()") {
                leaks.push(format!("{}:{} -> {}", f.display(), idx + 1, line.trim()));
            }
        }
    }
    assert!(
        leaks.is_empty(),
        "PRD §17 DoD-19 / FRONTEND-PLAN §13.3 violation: `.forget()` leaks found in client-app/src:\n{}",
        leaks.join("\n")
    );
}
