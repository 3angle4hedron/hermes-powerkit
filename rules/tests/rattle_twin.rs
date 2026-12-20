//! Shared-vector conformance and differential sweep for the hermes-rules auto-rule decision core.
//!
//! The Rust twin (`hermes_rules::rattle_wire`) is the oracle. When `HERMES_RULES_RATTLE_BIN`
//! points at the Rattle build (`rattle/build/hermes-rules-rattle`, set by `rattle/check.sh`),
//! every request is sent to that binary over the stdin/stdout process boundary and must answer
//! identically. Never FFI.

use hermes_rules::rattle_wire::{self as w, handle};
use std::collections::BTreeSet;
use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Stdio};

struct Vector {
    name: String,
    input: String,
    expect: String,
}

fn vectors_path() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("vectors")
        .join("auto-v1.jsonl")
}

fn load_vectors() -> Vec<Vector> {
    let text =
        std::fs::read_to_string(vectors_path()).expect("rules/vectors/auto-v1.jsonl readable");
    let mut out = Vec::new();
    for line in text.lines() {
        if line.trim().is_empty() {
            continue;
        }
        let v: serde_json::Value = serde_json::from_str(line).expect("vector line is JSON");
        out.push(Vector {
            name: v["name"].as_str().expect("name").to_string(),
            input: v["input"].as_str().expect("input").to_string(),
            expect: v["expect"].as_str().expect("expect").to_string(),
        });
    }
    out
}

fn rattle_bin() -> Option<PathBuf> {
    match std::env::var_os("HERMES_RULES_RATTLE_BIN") {
        Some(p) => {
            let path = PathBuf::from(p);
            assert!(
                path.is_file(),
                "HERMES_RULES_RATTLE_BIN={} is not a file",
                path.display()
            );
            Some(path)
        }
        None => {
            let p = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../rattle/build/hermes-rules-rattle");
            if p.is_file() {
                Some(p)
            } else {
                None
            }
        }
    }
}

fn run_bytes(bin: &PathBuf, input: &[u8]) -> String {
    let mut child = Command::new(bin)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn rattle binary");
    child
        .stdin
        .as_mut()
        .expect("stdin")
        .write_all(input)
        .expect("write request");
    let out = child.wait_with_output().expect("wait for rattle binary");
    assert!(
        out.status.success(),
        "rattle binary exited {:?}: {}",
        out.status,
        String::from_utf8_lossy(&out.stderr)
    );
    let text = String::from_utf8(out.stdout).expect("rattle stdout is UTF-8");
    assert!(
        text.ends_with('\n'),
        "response must end in LF, got {:?}",
        text
    );
    text[..text.len() - 1].to_string()
}

#[test]
fn vector_file_has_at_least_100_cases_covering_every_outcome() {
    let vs = load_vectors();
    assert!(vs.len() >= 100, "only {} vectors", vs.len());
    let expects: BTreeSet<&str> = vs.iter().map(|v| v.expect.as_str()).collect();
    for need in [
        "DUP",
        "NO",
        "ERR bad_header",
        "ERR bad_op",
        "ERR bad_fields",
        "ERR bad_hex",
        "ERR bad_utf8",
        "ERR non_ascii",
        "ERR bad_count",
        "ERR too_large",
        "ERR trailing_data",
        "ERR empty",
        "ERR personal-data",
        "ERR host-specific",
        "ERR too-verbose",
        "ERR not-directive",
        "ERR personal-path",
        "ERR too-long",
        "SKIP duplicate:0",
        "SKIP duplicate:1",
        "SKIP near-duplicate:0",
        "SKIP near-duplicate:1",
        "SKIP empty",
        "SKIP not-directive",
        "SKIP personal-data",
        "SKIP host-specific",
        "SKIP personal-path",
        "SKIP too-long",
    ] {
        assert!(expects.contains(need), "vectors miss outcome {need}");
    }
    assert!(
        vs.iter().any(|v| v.expect.starts_with("OK ")),
        "vectors miss an OK result"
    );
    assert!(
        vs.iter().any(|v| v.expect.starts_with("NEW ")),
        "vectors miss a NEW result"
    );
}

#[test]
fn vectors_pass_in_process_twin() {
    for v in &load_vectors() {
        assert_eq!(
            handle(&v.input),
            v.expect,
            "vector {} ({:?})",
            v.name,
            v.input
        );
    }
}

#[test]
fn vectors_pass_through_rattle_binary() {
    let Some(bin) = rattle_bin() else {
        eprintln!("skip: no rattle binary at HERMES_RULES_RATTLE_BIN or rattle/build/");
        return;
    };
    for v in &load_vectors() {
        let got = run_bytes(&bin, v.input.as_bytes());
        assert_eq!(got, v.expect, "rattle vector {} ({:?})", v.name, v.input);
    }
}

#[test]
fn raw_bytes_bad_utf8_and_size_boundary() {
    let Some(bin) = rattle_bin() else {
        eprintln!("skip: no rattle binary at HERMES_RULES_RATTLE_BIN or rattle/build/");
        return;
    };
    // Invalid UTF-8 cannot reach the twin's &str API; only the byte boundary sees it.
    assert_eq!(run_bytes(&bin, b"PK1 SLUG \xff\n"), "ERR bad_utf8");
    // Exactly MAX_INPUT bytes is accepted; one byte pair more is too_large.
    let prefix = "PK1 UNIQUE - ";
    let k = (w::MAX_INPUT - prefix.len() - 1) / 2;
    let exact = format!("{prefix}{}\n", "61".repeat(k));
    assert_eq!(exact.len(), w::MAX_INPUT);
    assert_eq!(run_bytes(&bin, exact.as_bytes()), "OK -");
    assert_eq!(handle(&exact), "OK -");
    let over = format!("{prefix}{}\n", "61".repeat(k + 1));
    assert_eq!(over.len(), w::MAX_INPUT + 2);
    assert_eq!(run_bytes(&bin, over.as_bytes()), "ERR too_large");
}

/// Deterministic xorshift for the differential sweep.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }
    fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }
    fn pick<'a, T>(&mut self, xs: &'a [T]) -> &'a T {
        &xs[self.below(xs.len() as u64) as usize]
    }
}

// ASCII-only pools: the wire refuses non-ASCII, so the Rattle ASCII folds and the Rust twin's
// Unicode functions are compared on the domain where they agree.
const VERBS: &[&str] = &[
    "Use", "Keep", "Never", "Always", "Run", "Check", "Read", "Write", "Make", "Add", "Prefer",
    "Avoid", "Verify", "Test", "Report", "Drop", "Pin", "Ship", "Rust", "The", "Agents", "You",
    "Cores", "Stop", "Store", "Wrap", "Preview", "Do",
];
const WORDS: &[&str] = &[
    "rust", "twin", "tests", "cargo", "rule", "rules", "tokens", "secret", "diff", "drift", "fmt",
    "clippy", "local", "pure", "core", "work", "done", "file", "files", "path", "note", "crate",
    "gate", "budget", "model", "profile", "stack", "sources", "every", "day", "now", "text",
    "body", "line", "word", "ok", "x", "ab", "must", "never", "always", "do", "not", "don't",
];
const SPECIALS: &[&str] = &[
    "2026-12-19",
    "2025-01-02",
    "localhost",
    "127.0.0.1",
    "/media/x",
    "C:\\tmp",
    "/home/alice/y",
    "/Users/alice/y",
    "~/projects/x",
    "~/.hermes/x",
    "hunter",
    "alice",
    "test",
    "12345",
    "()",
    "`code`",
    "foo(bar)",
    "a_b",
    "foo-bar",
    "2026-1-01",
];
const SEPS: &[&str] = &[
    " ",
    "  ",
    "\t",
    " ",
    "; ",
    ": ",
    ". ",
    " because ",
    " ",
    " ",
    ", ",
    " - ",
    "\n",
    " ",
];
const TAILS: &[&str] = &[".", "!", "?", ",", ";", ":", "", "", "", ")", "(", "`", "*"];
const LOGINS: &[&str] = &["", "hi", "hunter", "alice", "test", "abc", "bob"];
const HINTS: &[&str] = &["", "my-rule", "run-tests", "audit-sec", "x"];
const TAKEN: &[&str] = &[
    "run-tests",
    "my-rule",
    "rust",
    "rule",
    "alpha-beta",
    "run-tests-2",
];

fn gen_raw(rng: &mut Rng) -> String {
    let mut out = String::new();
    if rng.below(5) == 0 {
        out.push_str("2026-12-19 - ");
    }
    let n = 1 + rng.below(7);
    for i in 0..n {
        if i > 0 || !out.is_empty() {
            out.push_str(rng.pick(SEPS));
        }
        match rng.below(10) {
            0 | 1 | 2 => out.push_str(rng.pick(VERBS)),
            3 => out.push_str(rng.pick(SPECIALS)),
            _ => out.push_str(rng.pick(WORDS)),
        }
    }
    if rng.below(2) == 0 {
        out.push_str(rng.pick(TAILS));
    }
    assert!(out.is_ascii(), "generator produced non-ASCII: {out:?}");
    out
}

fn gen_slug(rng: &mut Rng) -> String {
    rng.pick(TAKEN).to_string()
}

#[test]
fn differential_sweep_against_rattle_binary() {
    let Some(bin) = rattle_bin() else {
        eprintln!("skip: no rattle binary");
        return;
    };
    let mut rng = Rng(0x243f_6a88_85a3_08d3);
    let mut compared = 0usize;
    for case in 0..2500usize {
        let raw = gen_raw(&mut rng);
        let raw2 = gen_raw(&mut rng);
        let login = rng.pick(LOGINS).to_string();
        let hint = rng.pick(HINTS).to_string();
        let req = if case.is_multiple_of(10) {
            // Deterministic decision-wrinkle template: exact condense/dedupe combinations.
            let raw_a = format!(
                "Use alpha{} beta",
                if case.is_multiple_of(20) {
                    "; "
                } else {
                    " and "
                }
            );
            w::encode_admit(
                &raw_a,
                "hunter",
                if case.is_multiple_of(3) { "alpha" } else { "" },
                &["Use alpha and beta.", "Use alpha; beta."],
                &["alpha", "alpha-2"],
            )
        } else {
            match rng.below(6) {
                0 => w::encode_condense(&raw, &login),
                1 => w::encode_normalize(&raw),
                2 => w::encode_neardup(&raw, &raw2),
                3 => w::encode_slug(&raw),
                4 => {
                    let base = gen_slug(&mut rng);
                    let mut taken = Vec::new();
                    let n = rng.below(4);
                    for _ in 0..n {
                        taken.push(*rng.pick(TAKEN));
                    }
                    w::encode_unique(&base, &taken)
                }
                _ => {
                    let mut existing_strings: Vec<String> = Vec::new();
                    let n = rng.below(3);
                    for _ in 0..n {
                        existing_strings.push(gen_raw(&mut rng));
                    }
                    let existing: Vec<&str> = existing_strings.iter().map(|s| s.as_str()).collect();
                    let mut taken = Vec::new();
                    let m = rng.below(3);
                    for _ in 0..m {
                        taken.push(*rng.pick(TAKEN));
                    }
                    w::encode_admit(&raw, &login, &hint, &existing, &taken)
                }
            }
        };
        let twin = handle(&req);
        let got = run_bytes(&bin, req.as_bytes());
        assert_eq!(got, twin, "differential mismatch on {req:?}");
        compared += 1;
    }
    assert!(compared >= 1000, "only {compared} differential cases");
}

#[test]
fn integration_process_path_agrees_with_twin() {
    let mut rng = Rng(0x1234_5678_9abc_def1);
    for _ in 0..100 {
        let raw = gen_raw(&mut rng);
        let login = rng.pick(LOGINS);
        assert_eq!(
            hermes_rules::rattle_integration::condense(&raw, login),
            hermes_rules::auto::condense(&raw, login)
        );
        let raw2 = gen_raw(&mut rng);
        assert_eq!(
            hermes_rules::rattle_integration::near_dup(&raw, &raw2),
            hermes_rules::auto::jaccard(&raw, &raw2) >= hermes_rules::auto::NEAR_DUP_THRESHOLD
        );
        assert_eq!(
            hermes_rules::rattle_integration::suggest_slug(&raw),
            hermes_rules::modules::suggest_slug(&raw)
        );
        let taken = [*rng.pick(TAKEN), *rng.pick(TAKEN)];
        assert_eq!(
            hermes_rules::rattle_integration::unique_slug("run-tests", &taken),
            hermes_rules::modules::unique_slug("run-tests", taken.iter().copied())
        );
        let existing_text = gen_raw(&mut rng);
        let existing = [existing_text.as_str()];
        assert_eq!(
            hermes_rules::rattle_integration::admit(&raw, login, "", &existing, &taken),
            twin_admit(&raw, login, "", &existing, &taken)
        );
    }
}

/// The admission decision computed directly from the library functions, for comparison.
fn twin_admit(
    raw: &str,
    login: &str,
    hint: &str,
    existing: &[&str],
    taken: &[&str],
) -> hermes_rules::rattle_integration::Admission {
    use hermes_rules::rattle_integration::Admission;
    let text = match hermes_rules::auto::condense(raw, login) {
        Ok(t) => t,
        Err(reason) => return Admission::Skip(reason),
    };
    let norm = hermes_rules::auto::normalize_rule_text(&text);
    for (i, ex) in existing.iter().enumerate() {
        if hermes_rules::auto::normalize_rule_text(ex) == norm {
            return Admission::Skip(format!("duplicate:{i}"));
        }
        if hermes_rules::auto::jaccard(ex, &text) >= hermes_rules::auto::NEAR_DUP_THRESHOLD {
            return Admission::Skip(format!("near-duplicate:{i}"));
        }
    }
    let base = if hint.is_empty() {
        hermes_rules::modules::suggest_slug(&text)
    } else {
        hint.to_string()
    };
    let slug = hermes_rules::modules::unique_slug(&base, taken.iter().copied());
    Admission::New { text, slug }
}
