//! Writes rules/vectors/auto-v1.jsonl. Every expectation is written by hand and asserted
//! against the pure-Rust twin (`hermes_rules::rattle_wire::handle`), the oracle the Rattle
//! core must match; a few structural cases assert shape instead of a literal string.
//!
//! usage: gen-vectors <out.jsonl>

use hermes_rules::rattle_wire::{self as w, field};
use serde_json::json;

fn ok(s: &str) -> String {
    format!("OK {}", field(s))
}

fn new(text: &str, slug: &str) -> String {
    format!("NEW {} {}", field(text), field(slug))
}

struct Builder {
    lines: Vec<String>,
}

impl Builder {
    fn add(&mut self, name: &str, req: String, expect: &str) {
        let got = w::handle(&req);
        assert_eq!(got, expect, "vector {name}: req={req:?}");
        self.lines
            .push(json!({"name": name, "input": req, "expect": got}).to_string());
    }

    fn add_shaped(&mut self, name: &str, req: String, check: impl FnOnce(&str)) {
        let got = w::handle(&req);
        check(&got);
        self.lines
            .push(json!({"name": name, "input": req, "expect": got}).to_string());
    }
}

fn tokens(prefix: &str, n: usize) -> String {
    let mut out = String::new();
    for i in 0..n {
        if i > 0 {
            out.push(' ');
        }
        out.push_str(&format!("{prefix}{i}"));
    }
    out
}

fn main() {
    let out = std::env::args()
        .nth(1)
        .expect("usage: gen-vectors <out.jsonl>");
    let mut b = Builder { lines: Vec::new() };
    let none: &[&str] = &[];

    // ---------------------------------------------------------------- condense
    b.add(
        "cond-basic",
        w::encode_condense("Use rust for every new tool.", "hunter"),
        &ok("Use rust for every new tool."),
    );
    b.add(
        "cond-date-dash",
        w::encode_condense("2026-12-19 - Always run the tests before claiming done.", "hunter"),
        &ok("Always run the tests before claiming done."),
    );
    b.add(
        "cond-date-colon",
        w::encode_condense("2026-12-19: Keep the twin in sync.", "hunter"),
        &ok("Keep the twin in sync."),
    );
    b.add(
        "cond-date-inline",
        w::encode_condense("Prefer cargo fmt on 2026-12-19 before commit.", "hunter"),
        &ok("Prefer cargo fmt on before commit."),
    );
    b.add(
        "cond-date-paren",
        w::encode_condense("Run tests (2026-12-19).", "hunter"),
        &ok("Run tests."),
    );
    b.add(
        "cond-date-mid-dash",
        w::encode_condense("Use rust 2026-01-01 - every day.", "hunter"),
        &ok("Use rust every day."),
    );
    b.add(
        "cond-date-multiple",
        w::encode_condense("Use rust 2026-01-01 2026-02-02 now.", "hunter"),
        &ok("Use rust now."),
    );
    b.add(
        "cond-date-only",
        w::encode_condense("2026-01-01", "hunter"),
        "ERR empty",
    );
    b.add(
        "cond-date-bad-shape",
        w::encode_condense("Use rust 2026-1-01 now.", "hunter"),
        &ok("Use rust 2026-1-01 now."),
    );
    b.add(
        "cond-personal",
        w::encode_condense("Always ask hunter before pushing.", "hunter"),
        "ERR personal-data",
    );
    b.add(
        "cond-personal-upper",
        w::encode_condense("Keep the HUNTER rule.", "hunter"),
        "ERR personal-data",
    );
    b.add(
        "cond-login-short",
        w::encode_condense("Keep hi there.", "hi"),
        &ok("Keep hi there."),
    );
    b.add(
        "cond-login-three",
        w::encode_condense("Keep abc there.", "abc"),
        "ERR personal-data",
    );
    b.add(
        "cond-login-word-boundary",
        w::encode_condense("Keep the teser green.", "test"),
        &ok("Keep the teser green."),
    );
    b.add(
        "cond-login-word-exact",
        w::encode_condense("Keep the test green.", "test"),
        "ERR personal-data",
    );
    b.add(
        "cond-login-empty",
        w::encode_condense("Use rust now.", ""),
        &ok("Use rust now."),
    );
    b.add(
        "cond-login-in-tilde-path",
        w::encode_condense("Read ~/hunter/.hermes now.", "hunter"),
        "ERR personal-data",
    );
    b.add(
        "cond-host-localhost",
        w::encode_condense("Use the localhost gateway.", ""),
        "ERR host-specific",
    );
    b.add(
        "cond-host-loopback",
        w::encode_condense("Use 127.0.0.1 for api.", ""),
        "ERR host-specific",
    );
    b.add(
        "cond-host-media",
        w::encode_condense("Read files from /media/disk now.", ""),
        "ERR host-specific",
    );
    b.add(
        "cond-host-windows",
        w::encode_condense("Run C:\\tools\\bin now.", ""),
        "ERR host-specific",
    );
    b.add(
        "cond-host-home-after-eq",
        w::encode_condense("Use x=/home/alice/y now.", ""),
        "ERR host-specific",
    );
    b.add(
        "cond-host-users-after-eq",
        w::encode_condense("Use x=/Users/alice/y now.", ""),
        "ERR host-specific",
    );
    b.add(
        "cond-sanitize-home",
        w::encode_condense("Read /home/alice/.hermes/config now.", "hunter"),
        &ok("Read ~/.hermes/config now."),
    );
    b.add(
        "cond-sanitize-users",
        w::encode_condense("Read /Users/alice/.hermes/config now.", "hunter"),
        &ok("Read ~/.hermes/config now."),
    );
    b.add(
        "cond-sanitize-paren",
        w::encode_condense("Read (/home/alice/.hermes/config) now.", "hunter"),
        &ok("Read now."),
    );
    b.add(
        "cond-sanitize-quote",
        w::encode_condense("Read \"/home/alice/.hermes/config\" now.", "hunter"),
        &ok("Read \"~/.hermes/config\" now."),
    );
    b.add(
        "cond-private-path",
        w::encode_condense("Read ~/projects/notes now.", "hunter"),
        "ERR personal-path",
    );
    b.add(
        "cond-dot-path",
        w::encode_condense("Read ~/.hermes/config now.", "hunter"),
        &ok("Read ~/.hermes/config now."),
    );
    b.add(
        "cond-private-tilde-after-eq",
        w::encode_condense("Read x=~/notes now.", "hunter"),
        "ERR personal-path",
    );
    b.add(
        "cond-empty-ws",
        w::encode_condense("   ", "hunter"),
        "ERR empty",
    );
    b.add(
        "cond-empty",
        w::encode_condense("", "hunter"),
        "ERR empty",
    );
    b.add(
        "cond-empty-parens",
        w::encode_condense("()", ""),
        "ERR empty",
    );
    let verbose = format!("Use rust {}", "for every tool ".repeat(40));
    b.add(
        "cond-too-verbose",
        w::encode_condense(&verbose, ""),
        "ERR too-verbose",
    );
    b.add(
        "cond-not-directive",
        w::encode_condense("Rust is a language.", ""),
        "ERR not-directive",
    );
    b.add(
        "cond-must",
        w::encode_condense("The core must stay pure.", ""),
        &ok("The core must stay pure."),
    );
    b.add(
        "cond-never",
        w::encode_condense("Cores never leak secrets.", ""),
        &ok("Cores never leak secrets."),
    );
    b.add(
        "cond-always",
        w::encode_condense("You always keep the twin.", ""),
        &ok("You always keep the twin."),
    );
    b.add(
        "cond-do-not",
        w::encode_condense("Agents do not delete files.", ""),
        &ok("Agents do not delete files."),
    );
    b.add(
        "cond-dont",
        w::encode_condense("Agents don't delete files.", ""),
        &ok("Agents don't delete files."),
    );
    b.add(
        "cond-parens",
        w::encode_condense("Always run the tests (twice) before claiming done.", ""),
        &ok("Always run the tests before claiming done."),
    );
    b.add(
        "cond-code-parens",
        w::encode_condense("Keep `foo(bar)` exactly.", ""),
        &ok("Keep `foo(bar)` exactly."),
    );
    b.add(
        "cond-clauses",
        w::encode_condense("Always keep the twin; use the process boundary: never FFI.", ""),
        &ok("Always keep the twin; use the process boundary: never FFI."),
    );
    let long_second = format!("Use alpha; {}", "beta ".repeat(40));
    b.add(
        "cond-clause-break",
        w::encode_condense(&long_second, ""),
        &ok("Use alpha."),
    );
    let long_first = format!("Use {}", "a".repeat(200));
    b.add(
        "cond-first-clause-long",
        w::encode_condense(&long_first, ""),
        &ok("Use."),
    );
    b.add(
        "cond-trailing-cut",
        w::encode_condense("Always run tests, then stop,", ""),
        &ok("Always run tests, then stop."),
    );
    b.add(
        "cond-excl",
        w::encode_condense("Always run tests!", ""),
        &ok("Always run tests!"),
    );
    b.add(
        "cond-question",
        w::encode_condense("Check tests?", ""),
        &ok("Check tests?"),
    );
    b.add(
        "cond-cap",
        w::encode_condense("use rust only.", ""),
        &ok("Use rust only."),
    );
    b.add(
        "cond-newline-tabs",
        w::encode_condense("Always\trun\n\tthe tests.", ""),
        &ok("Always run the tests."),
    );
    b.add(
        "cond-collapse",
        w::encode_condense("Keep   the   twin.", ""),
        &ok("Keep the twin."),
    );
    b.add(
        "cond-clause-colon",
        w::encode_condense("Never drop the twin: keep both sides.", ""),
        &ok("Never drop the twin: keep both sides."),
    );
    b.add(
        "cond-because",
        w::encode_condense("Keep the twin because the diff catches drift.", ""),
        &ok("Keep the twin because the diff catches drift."),
    );
    b.add(
        "cond-period-clause",
        w::encode_condense("Stop using unwrap. Keep errors explicit.", ""),
        &ok("Stop using unwrap. Keep errors explicit."),
    );
    b.add(
        "cond-comma-trail-clause",
        w::encode_condense("Use rust everywhere; keep the twin,", ""),
        &ok("Use rust everywhere; keep the twin."),
    );
    b.add(
        "cond-first-cap-bang",
        w::encode_condense("prefer rust!", ""),
        &ok("Prefer rust!"),
    );
    let boundary = format!("Use {}", "a".repeat(155));
    b.add(
        "cond-160-boundary",
        w::encode_condense(&boundary, ""),
        &ok(&format!("{boundary}.")),
    );
    let too_long = format!("Use {}", "a".repeat(156));
    b.add(
        "cond-too-long",
        w::encode_condense(&too_long, ""),
        "ERR too-long",
    );
    let many_words = format!("Use {}", "word ".repeat(40));
    b.add_shaped(
        "cond-hard-truncate",
        w::encode_condense(&many_words, ""),
        |got| {
            let hex = got.strip_prefix("OK ").expect("OK response");
            let text = w::unhex(hex).expect("hex text");
            assert!(text.chars().count() <= 160, "len {}", text.chars().count());
            assert!(text.starts_with("Use word word"), "{text}");
            assert!(text.ends_with('.'), "{text}");
        },
    );
    b.add(
        "cond-empty-after-strip",
        w::encode_condense("   ()   ", ""),
        "ERR empty",
    );

    // ---------------------------------------------------------------- normalize
    b.add(
        "norm-backticks",
        w::encode_normalize("Use `**rust**` only"),
        &ok("use rust only"),
    );
    b.add(
        "norm-ws",
        w::encode_normalize("Use   rust\tnow\n"),
        &ok("use rust now"),
    );
    b.add(
        "norm-upper",
        w::encode_normalize("ALWAYS Keep The Twin"),
        &ok("always keep the twin"),
    );
    b.add(
        "norm-stars",
        w::encode_normalize("Use *rust* only"),
        &ok("use rust only"),
    );
    b.add(
        "norm-only-markers",
        w::encode_normalize("`*`"),
        &ok(""),
    );
    b.add("norm-empty", w::encode_normalize(""), &ok(""));
    b.add("norm-spaces", w::encode_normalize("   "), &ok(""));
    b.add(
        "norm-punct",
        w::encode_normalize("Keep (the) twin!"),
        &ok("keep (the) twin!"),
    );
    b.add(
        "norm-newlines",
        w::encode_normalize("a\nb"),
        &ok("a b"),
    );
    b.add(
        "norm-markers-inside",
        w::encode_normalize("`code` and `more`"),
        &ok("code and more"),
    );
    b.add(
        "norm-leading-star",
        w::encode_normalize("* Never delete."),
        &ok("never delete."),
    );
    b.add(
        "norm-tabs-ends",
        w::encode_normalize("\tKeep\t"),
        &ok("keep"),
    );

    // ---------------------------------------------------------------- neardup
    b.add(
        "nd-same",
        w::encode_neardup("Always run the tests.", "Always run the tests."),
        "DUP",
    );
    b.add(
        "nd-punct",
        w::encode_neardup("Always run the tests.", "Always run the tests!"),
        "DUP",
    );
    b.add(
        "nd-case",
        w::encode_neardup("Rust Tool", "rust tool"),
        "DUP",
    );
    b.add(
        "nd-underscore",
        w::encode_neardup("foo_bar", "foo bar"),
        "DUP",
    );
    b.add(
        "nd-disjoint",
        w::encode_neardup("alpha beta", "gamma delta"),
        "NO",
    );
    b.add(
        "nd-partial",
        w::encode_neardup("alpha beta", "alpha gamma"),
        "NO",
    );
    b.add("nd-empty-both", w::encode_neardup("", ""), "DUP");
    b.add("nd-empty-one", w::encode_neardup("", "alpha beta"), "NO");
    b.add(
        "nd-punct-only-both",
        w::encode_neardup("--- ***", "!!! ???"),
        "DUP",
    );
    let thr_a = tokens("t", 11);
    let thr_b = tokens("t", 20);
    b.add(
        "nd-threshold-yes",
        w::encode_neardup(&thr_a, &thr_b),
        "DUP",
    );
    let thr_no_a = tokens("x", 6);
    let thr_no_b = tokens("x", 11);
    b.add(
        "nd-threshold-no",
        w::encode_neardup(&thr_no_a, &thr_no_b),
        "NO",
    );
    b.add(
        "nd-short-tokens-ignored",
        w::encode_neardup("a b", "c d"),
        "DUP",
    );
    b.add(
        "nd-similar-rules",
        w::encode_neardup(
            "Always run the tests before claiming done.",
            "Always run the test before claiming done.",
        ),
        "DUP",
    );
    let near_a = tokens("q", 10);
    let near_b = format!("{} {}", near_a, tokens("z", 8));
    b.add(
        "nd-over-threshold",
        w::encode_neardup(&near_a, &near_b),
        "DUP",
    );

    // ---------------------------------------------------------------- slug
    b.add(
        "slug-basic",
        w::encode_slug("Always run the tests before claiming done."),
        &ok("run-tests-claiming-done"),
    );
    b.add("slug-empty", w::encode_slug(""), &ok("rule"));
    b.add("slug-stop", w::encode_slug("a an the of to"), &ok("rule"));
    b.add(
        "slug-stack",
        w::encode_slug("Rust-only tools, CLIs and services"),
        &ok("rust-tools-clis-services"),
    );
    b.add(
        "slug-underscore",
        w::encode_slug("Use e.g. foo_bar baz"),
        &ok("foo-bar-baz"),
    );
    b.add(
        "slug-digits",
        w::encode_slug("Keep 123 456 789"),
        &ok("123-456-789"),
    );
    b.add(
        "slug-cap-four",
        w::encode_slug("alpha beta gamma delta epsilon zeta"),
        &ok("alpha-beta-gamma-delta"),
    );
    b.add("slug-short", w::encode_slug("x y z"), &ok("rule"));
    b.add(
        "slug-stop-all",
        w::encode_slug("never always must keep"),
        &ok("rule"),
    );
    b.add("slug-upper", w::encode_slug("Rust CLI Tools"), &ok("rust-cli-tools"));
    b.add(
        "slug-punct",
        w::encode_slug("Rust: CLI, tools!"),
        &ok("rust-cli-tools"),
    );
    b.add("slug-one", w::encode_slug("foo"), &ok("foo"));
    b.add("slug-two-char", w::encode_slug("ab cd ef"), &ok("rule"));
    b.add("slug-spaces", w::encode_slug("   "), &ok("rule"));

    // ---------------------------------------------------------------- unique
    b.add("uniq-free", w::encode_unique("run-tests", none), &ok("run-tests"));
    b.add(
        "uniq-taken",
        w::encode_unique("run-tests", &["run-tests"]),
        &ok("run-tests-2"),
    );
    b.add(
        "uniq-taken-two",
        w::encode_unique("run-tests", &["run-tests", "run-tests-2"]),
        &ok("run-tests-3"),
    );
    b.add(
        "uniq-taken-three",
        w::encode_unique("run-tests", &["run-tests", "run-tests-2", "run-tests-3"]),
        &ok("run-tests-4"),
    );
    b.add(
        "uniq-other",
        w::encode_unique("run-tests", &["other", "more"]),
        &ok("run-tests"),
    );
    b.add(
        "uniq-a",
        w::encode_unique("a", &["a", "a-2"]),
        &ok("a-3"),
    );
    b.add("uniq-x", w::encode_unique("x", &["y"]), &ok("x"));
    let mut all_taken: Vec<String> = vec!["base".to_string()];
    for i in 2..1000 {
        all_taken.push(format!("base-{i}"));
    }
    let all_refs: Vec<&str> = all_taken.iter().map(|s| s.as_str()).collect();
    b.add("uniq-exhausted", w::encode_unique("base", &all_refs), &ok("base-x"));
    b.add(
        "uniq-single-char",
        w::encode_unique("a", &["a"]),
        &ok("a-2"),
    );

    // ---------------------------------------------------------------- admit
    b.add(
        "admit-new-suggest",
        w::encode_admit(
            "Always run the tests before claiming done.",
            "hunter",
            "",
            none,
            none,
        ),
        &new("Always run the tests before claiming done.", "run-tests-claiming-done"),
    );
    b.add(
        "admit-new-hint",
        w::encode_admit(
            "Always run the tests before claiming done.",
            "hunter",
            "my-rule",
            none,
            none,
        ),
        &new("Always run the tests before claiming done.", "my-rule"),
    );
    b.add(
        "admit-hint-collision",
        w::encode_admit(
            "Always run the tests before claiming done.",
            "hunter",
            "my-rule",
            none,
            &["my-rule"],
        ),
        &new("Always run the tests before claiming done.", "my-rule-2"),
    );
    b.add(
        "admit-hint-two-collisions",
        w::encode_admit(
            "Always run the tests before claiming done.",
            "hunter",
            "my-rule",
            none,
            &["my-rule", "my-rule-2"],
        ),
        &new("Always run the tests before claiming done.", "my-rule-3"),
    );
    b.add(
        "admit-dup-exact",
        w::encode_admit(
            "Always run the tests before claiming done.",
            "hunter",
            "",
            &["always run the tests before claiming done."],
            none,
        ),
        "SKIP duplicate:0",
    );
    b.add(
        "admit-dup-normalized",
        w::encode_admit(
            "Always run the tests before claiming done.",
            "hunter",
            "",
            &["Always run the `tests` before claiming done."],
            none,
        ),
        "SKIP duplicate:0",
    );
    b.add(
        "admit-dup-index",
        w::encode_admit(
            "Never skip tests.",
            "hunter",
            "",
            &["Keep the twin.", "Never skip tests."],
            none,
        ),
        "SKIP duplicate:1",
    );
    b.add(
        "admit-near",
        w::encode_admit(
            "Always run the tests before claiming done.",
            "hunter",
            "",
            &["Always run the test before claiming done."],
            none,
        ),
        "SKIP near-duplicate:0",
    );
    b.add(
        "admit-near-index",
        w::encode_admit(
            "Always run the tests before claiming done.",
            "hunter",
            "",
            &["Completely unrelated words here", "Always run the test before claiming done."],
            none,
        ),
        "SKIP near-duplicate:1",
    );
    b.add(
        "admit-skip-not-directive",
        w::encode_admit("Rust is a language.", "hunter", "", none, none),
        "SKIP not-directive",
    );
    b.add(
        "admit-skip-personal",
        w::encode_admit("Always ask hunter before pushing.", "hunter", "", none, none),
        "SKIP personal-data",
    );
    b.add(
        "admit-skip-host",
        w::encode_admit("Use localhost now.", "hunter", "", none, none),
        "SKIP host-specific",
    );
    b.add(
        "admit-skip-empty",
        w::encode_admit("", "hunter", "", none, none),
        "SKIP empty",
    );
    b.add(
        "admit-skip-private",
        w::encode_admit("Read ~/projects/notes.", "hunter", "", none, none),
        "SKIP personal-path",
    );
    b.add(
        "admit-skip-too-long",
        w::encode_admit(&format!("Use {}", "a".repeat(156)), "hunter", "", none, none),
        "SKIP too-long",
    );
    b.add(
        "admit-combined",
        w::encode_admit(
            "Always run the tests before claiming done.",
            "hunter",
            "",
            &["Keep the twin.", "Never skip the tests."],
            &["run-tests-claiming-done"],
        ),
        &new("Always run the tests before claiming done.", "run-tests-claiming-done-2"),
    );
    b.add(
        "admit-capitalize",
        w::encode_admit("use rust now.", "hunter", "", none, none),
        &new("Use rust now.", "rust-now"),
    );
    b.add(
        "admit-first-dup-wins",
        w::encode_admit(
            "Always run the tests before claiming done.",
            "hunter",
            "",
            &["Always run the tests before claiming done.", "Always run the tests before claiming done."],
            none,
        ),
        "SKIP duplicate:0",
    );

    // ---------------------------------------------------------------- protocol
    b.add("proto-no-lf", "PK1 SLUG 61".to_string(), "ERR bad_header");
    b.add("proto-empty", "\n".to_string(), "ERR bad_header");
    b.add(
        "proto-double-lf",
        "PK1 SLUG 61\n\n".to_string(),
        "ERR trailing_data",
    );
    b.add(
        "proto-two-lines",
        "PK1 SLUG 61\nPK1 SLUG 62\n".to_string(),
        "ERR trailing_data",
    );
    b.add("proto-bad-magic", "PK2 SLUG 61\n".to_string(), "ERR bad_header");
    b.add("proto-only-magic", "PK1\n".to_string(), "ERR bad_op");
    b.add("proto-bad-op", "PK1 NOPE 61\n".to_string(), "ERR bad_op");
    b.add(
        "proto-short-condense",
        "PK1 CONDENSE 61\n".to_string(),
        "ERR bad_fields",
    );
    b.add(
        "proto-double-space",
        "PK1 CONDENSE  61 62\n".to_string(),
        "ERR bad_fields",
    );
    b.add("proto-no-arg", "PK1 SLUG\n".to_string(), "ERR bad_fields");
    b.add("proto-odd-hex", "PK1 SLUG 6\n".to_string(), "ERR bad_hex");
    b.add("proto-upper-hex", "PK1 SLUG 6A\n".to_string(), "ERR bad_hex");
    b.add("proto-bad-hex", "PK1 SLUG zz\n".to_string(), "ERR bad_hex");
    b.add("proto-non-ascii", "PK1 SLUG c3a9\n".to_string(), "ERR non_ascii");
    b.add("proto-bad-utf8", "PK1 SLUG ff\n".to_string(), "ERR bad_utf8");
    b.add(
        "proto-admit-bad-count",
        "PK1 ADMIT 61 62 63 x 0\n".to_string(),
        "ERR bad_count",
    );
    b.add(
        "proto-admit-short",
        "PK1 ADMIT 61 62 63 0\n".to_string(),
        "ERR bad_fields",
    );
    b.add(
        "proto-admit-extra",
        "PK1 ADMIT 61 62 63 0 0 extra\n".to_string(),
        "ERR bad_fields",
    );
    b.add(
        "proto-admit-missing-taken-count",
        "PK1 ADMIT 61 62 63 1 61\n".to_string(),
        "ERR bad_fields",
    );
    b.add(
        "proto-unique-no-arg",
        "PK1 UNIQUE\n".to_string(),
        "ERR bad_fields",
    );
    b.add("proto-slug-empty", "PK1 SLUG -\n".to_string(), &ok("rule"));
    b.add("proto-empty-condense", "PK1 CONDENSE - -\n".to_string(), "ERR empty");
    let huge = format!("PK1 SLUG {}\n", "61".repeat(40000));
    b.add("proto-too-large", huge, "ERR too_large");

    let mut text = String::new();
    for line in &b.lines {
        text.push_str(line);
        text.push('\n');
    }
    std::fs::write(&out, text).expect("write vectors");
    println!("wrote {} vectors to {out}", b.lines.len());
}
