//! Wire format v1 for the hermes-rules auto-rule decision core (see `rules/WIRE.md`).
//!
//! The pure-Rust twin of `rattle/core/src/main.rt`: given a request line it answers the same
//! response line as the Rattle build. It calls the real decision functions in
//! [`crate::auto`] and [`crate::modules`] so there is one source of truth.
//!
//! Wire text fields are lowercase hex; a single `-` means the empty string. Decoded fields must
//! be ASCII: the Rattle core folds with ASCII case/whitespace rules, so non-ASCII input is
//! refused (`ERR non_ascii`) and callers fall back to the full Unicode Rust functions.

use crate::auto::{self, NEAR_DUP_THRESHOLD};
use crate::modules;

/// Largest request the core accepts, before the `too_large` refusal.
pub const MAX_INPUT: usize = 65536;

/// Encode text as lowercase hex pairs. An empty string is `-`.
pub fn field(s: &str) -> String {
    if s.is_empty() {
        return "-".to_string();
    }
    hex(s)
}

/// Encode text as lowercase hex pairs (empty stays empty).
pub fn hex(s: &str) -> String {
    s.bytes().map(|b| format!("{b:02x}")).collect()
}

fn nibble(c: u8) -> Option<u8> {
    match c {
        b'0'..=b'9' => Some(c - b'0'),
        b'a'..=b'f' => Some(c - b'a' + 10),
        _ => None,
    }
}

/// Decode one wire field to ASCII text. `-` is the empty string.
pub fn unhex(s: &str) -> Result<String, &'static str> {
    if s == "-" {
        return Ok(String::new());
    }
    let b = s.as_bytes();
    if !b.len().is_multiple_of(2) {
        return Err("bad_hex");
    }
    let mut out = Vec::with_capacity(b.len() / 2);
    let mut i = 0;
    while i < b.len() {
        let hi = nibble(b[i]).ok_or("bad_hex")?;
        let lo = nibble(b[i + 1]).ok_or("bad_hex")?;
        out.push((hi << 4) | lo);
        i += 2;
    }
    let text = String::from_utf8(out).map_err(|_| "bad_utf8")?;
    if !text.is_ascii() {
        return Err("non_ascii");
    }
    Ok(text)
}

fn parse_count(s: &str) -> Result<usize, &'static str> {
    if s.is_empty() || s.len() > 6 {
        return Err("bad_count");
    }
    let mut n: usize = 0;
    for b in s.bytes() {
        if !b.is_ascii_digit() {
            return Err("bad_count");
        }
        n = n * 10 + (b - b'0') as usize;
    }
    Ok(n)
}

fn split_request(body: &str) -> Result<Vec<&str>, &'static str> {
    let mut parts: Vec<&str> = Vec::new();
    for tok in body.split(' ') {
        if tok.is_empty() {
            return Err("bad_fields");
        }
        parts.push(tok);
    }
    Ok(parts)
}

fn admit(raw: &str, login: &str, hint: &str, existing: &[String], taken: &[String]) -> String {
    let text = match auto::condense(raw, login) {
        Ok(t) => t,
        Err(reason) => return format!("SKIP {reason}"),
    };
    let norm = auto::normalize_rule_text(&text);
    for (i, ex) in existing.iter().enumerate() {
        if auto::normalize_rule_text(ex) == norm {
            return format!("SKIP duplicate:{i}");
        }
        if auto::jaccard(ex, &text) >= NEAR_DUP_THRESHOLD {
            return format!("SKIP near-duplicate:{i}");
        }
    }
    let base = if hint.is_empty() {
        modules::suggest_slug(&text)
    } else {
        hint.to_string()
    };
    let slug = modules::unique_slug(&base, taken.iter().map(|s| s.as_str()));
    format!("NEW {} {}", field(&text), field(&slug))
}

/// Full request-to-response step; the response has no trailing LF.
pub fn handle(input: &str) -> String {
    if input.len() > MAX_INPUT {
        return String::from("ERR too_large");
    }
    let body = match input.strip_suffix('\n') {
        Some(b) => b,
        None => return String::from("ERR bad_header"),
    };
    if body.is_empty() {
        return String::from("ERR bad_header");
    }
    if body.contains('\n') {
        return String::from("ERR trailing_data");
    }
    let parts = match split_request(body) {
        Ok(p) => p,
        Err(e) => return format!("ERR {e}"),
    };
    if parts[0] != "PK1" {
        return String::from("ERR bad_header");
    }
    if parts.len() < 2 {
        return String::from("ERR bad_op");
    }
    match parts[1] {
        "CONDENSE" => {
            if parts.len() != 4 {
                return String::from("ERR bad_fields");
            }
            let raw = match unhex(parts[2]) {
                Ok(v) => v,
                Err(e) => return format!("ERR {e}"),
            };
            let login = match unhex(parts[3]) {
                Ok(v) => v,
                Err(e) => return format!("ERR {e}"),
            };
            match auto::condense(&raw, &login) {
                Ok(t) => format!("OK {}", field(&t)),
                Err(reason) => format!("ERR {reason}"),
            }
        }
        "NORMALIZE" => {
            if parts.len() != 3 {
                return String::from("ERR bad_fields");
            }
            let text = match unhex(parts[2]) {
                Ok(v) => v,
                Err(e) => return format!("ERR {e}"),
            };
            format!("OK {}", field(&auto::normalize_rule_text(&text)))
        }
        "NEARDUP" => {
            if parts.len() != 4 {
                return String::from("ERR bad_fields");
            }
            let a = match unhex(parts[2]) {
                Ok(v) => v,
                Err(e) => return format!("ERR {e}"),
            };
            let b = match unhex(parts[3]) {
                Ok(v) => v,
                Err(e) => return format!("ERR {e}"),
            };
            if auto::jaccard(&a, &b) >= NEAR_DUP_THRESHOLD {
                String::from("DUP")
            } else {
                String::from("NO")
            }
        }
        "SLUG" => {
            if parts.len() != 3 {
                return String::from("ERR bad_fields");
            }
            let text = match unhex(parts[2]) {
                Ok(v) => v,
                Err(e) => return format!("ERR {e}"),
            };
            format!("OK {}", field(&modules::suggest_slug(&text)))
        }
        "UNIQUE" => {
            if parts.len() < 3 {
                return String::from("ERR bad_fields");
            }
            let base = match unhex(parts[2]) {
                Ok(v) => v,
                Err(e) => return format!("ERR {e}"),
            };
            let mut taken: Vec<String> = Vec::new();
            for tok in &parts[3..] {
                match unhex(tok) {
                    Ok(v) => taken.push(v),
                    Err(e) => return format!("ERR {e}"),
                }
            }
            let slug = modules::unique_slug(&base, taken.iter().map(|s| s.as_str()));
            format!("OK {}", field(&slug))
        }
        "ADMIT" => {
            if parts.len() < 7 {
                return String::from("ERR bad_fields");
            }
            let raw = match unhex(parts[2]) {
                Ok(v) => v,
                Err(e) => return format!("ERR {e}"),
            };
            let login = match unhex(parts[3]) {
                Ok(v) => v,
                Err(e) => return format!("ERR {e}"),
            };
            let hint = match unhex(parts[4]) {
                Ok(v) => v,
                Err(e) => return format!("ERR {e}"),
            };
            let n_existing = match parse_count(parts[5]) {
                Ok(n) => n,
                Err(e) => return format!("ERR {e}"),
            };
            let mut idx = 6usize;
            if parts.len() < idx + n_existing + 1 {
                return String::from("ERR bad_fields");
            }
            let mut existing: Vec<String> = Vec::new();
            let mut k = 0usize;
            while k < n_existing {
                match unhex(parts[idx + k]) {
                    Ok(v) => existing.push(v),
                    Err(e) => return format!("ERR {e}"),
                }
                k += 1;
            }
            idx += n_existing;
            let n_taken = match parse_count(parts[idx]) {
                Ok(n) => n,
                Err(e) => return format!("ERR {e}"),
            };
            idx += 1;
            if parts.len() != idx + n_taken {
                return String::from("ERR bad_fields");
            }
            let mut taken: Vec<String> = Vec::new();
            let mut t = 0usize;
            while t < n_taken {
                match unhex(parts[idx + t]) {
                    Ok(v) => taken.push(v),
                    Err(e) => return format!("ERR {e}"),
                }
                t += 1;
            }
            admit(&raw, &login, &hint, &existing, &taken)
        }
        _ => String::from("ERR bad_op"),
    }
}

/// Encode a CONDENSE request.
pub fn encode_condense(raw: &str, login: &str) -> String {
    format!("PK1 CONDENSE {} {}\n", field(raw), field(login))
}

/// Encode a NORMALIZE request.
pub fn encode_normalize(text: &str) -> String {
    format!("PK1 NORMALIZE {}\n", field(text))
}

/// Encode a NEARDUP request.
pub fn encode_neardup(a: &str, b: &str) -> String {
    format!("PK1 NEARDUP {} {}\n", field(a), field(b))
}

/// Encode a SLUG request.
pub fn encode_slug(text: &str) -> String {
    format!("PK1 SLUG {}\n", field(text))
}

/// Encode a UNIQUE request.
pub fn encode_unique(base: &str, taken: &[&str]) -> String {
    let mut out = format!("PK1 UNIQUE {}", field(base));
    for t in taken {
        out.push(' ');
        out.push_str(&field(t));
    }
    out.push('\n');
    out
}

/// Encode an ADMIT request.
pub fn encode_admit(
    raw: &str,
    login: &str,
    hint: &str,
    existing: &[&str],
    taken: &[&str],
) -> String {
    let mut out = format!(
        "PK1 ADMIT {} {} {} {}",
        field(raw),
        field(login),
        field(hint),
        existing.len()
    );
    for ex in existing {
        out.push(' ');
        out.push_str(&field(ex));
    }
    out.push(' ');
    out.push_str(&taken.len().to_string());
    for t in taken {
        out.push(' ');
        out.push_str(&field(t));
    }
    out.push('\n');
    out
}
