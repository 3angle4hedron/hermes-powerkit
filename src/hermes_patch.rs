//! Hermes Agent host patches owned by the Powerkit.
//!
//! 1. SOUL seeding: Hermes seeds a brand-new profile's `SOUL.md` from its generic `DEFAULT_SOUL_MD`
//!    template (`hermes_cli/profiles_initialization.py`). The Powerkit wants every new SOUL built
//!    off the default profile's SOUL (`~/.hermes/SOUL.md`) instead. The patch changes that one
//!    line in place, idempotently; `setup`, `consolidate` and `sync-souls` re-apply it after a
//!    `hermes update` that restores the stock line.
//!
//! 2. Role SOUL + focused skills: every profile create from the desktop/phone/web UI or
//!    `hermes profile create --description` goes through `provision_profile(request)` in
//!    `hermes_cli/profile_provision.py`. When `request.soul` is empty and `request.description`
//!    has text, the patch builds SOUL = root default SOUL + the Powerkit role/scope-lock section
//!    (the same text `profiles::role_prompt` produces) and passes it as `soul=`. After the create
//!    it removes the shared library (`~/.agents/skills`) from that profile's
//!    `skills.external_dirs`, copies the kept/selected skills (or a description-matched subset)
//!    into the profile's own `skills/` folder, and leaves a plain profile (no description, no
//!    keep list) alone. `keep_skills=("*",)` explicitly keeps the full shared library.

use std::fs;
use std::path::{Path, PathBuf};

use crate::util::{home, Step};

const MARKER: &str = "default_soul = profile_dir.parent.parent / \"SOUL.md\"";

const OLD_LINE: &str = "        _seed_file_if_missing(profile_dir / \"SOUL.md\", DEFAULT_SOUL_MD)";

const NEW_BLOCK: &str = r#"        template = DEFAULT_SOUL_MD
        # Powerkit: every new SOUL is built off the default profile's SOUL (persona + rules),
        # not the generic template. Staging sits beside the final profile dir under profiles/.
        try:
            default_soul = profile_dir.parent.parent / "SOUL.md"
            if default_soul.is_file():
                text = default_soul.read_text(encoding="utf-8")
                if text.strip():
                    template = text
        except OSError:
            pass
        _seed_file_if_missing(profile_dir / "SOUL.md", template)"#;

// ---- patch #2: role SOUL + focused skills in provision_profile ----

const PROVISION_MARKER: &str = "# Powerkit role SOUL";

const PROVISION_IMPORT_OLD: &str = r#"    from hermes_cli import profiles

    with _create_lock(request.name):
        path = profiles.create_profile(
"#;

const PROVISION_IMPORT_NEW: &str = r#"    from hermes_cli import profiles

    # Powerkit role SOUL: a description turns into default SOUL + role/scope-lock section.
    _pk_role_soul = _powerkit_role_soul(request)
    with _create_lock(request.name):
        path = profiles.create_profile(
"#;

const PROVISION_SOUL_OLD: &str = "            sync_imports=request.sync_imports, soul=request.soul, seed_model=request.mirror_credentials,\n";

const PROVISION_SOUL_NEW: &str = "            sync_imports=request.sync_imports, soul=_pk_role_soul if _pk_role_soul is not None else request.soul, seed_model=request.mirror_credentials,\n";

const PROVISION_RESULT_OLD: &str = "    result = ProvisionResult(path=path)\n";

const PROVISION_RESULT_NEW: &str = "    result = ProvisionResult(path=path)\n    # Powerkit focused skills: kept/selected skills live in the profile's own skills/ folder.\n    _pk_scope_skills(request, path, result)\n";

const PROVISION_KEEP_OLD: &str = r#"    if request.keep_skills:
        result.skills_disabled = step("skill selection", lambda: disable_unselected_skills(path, request.keep_skills),
                                      default=0)
"#;

const PROVISION_KEEP_NEW: &str = r#"    if request.keep_skills and not ({"*", "all"} & set(request.keep_skills)):
        result.skills_disabled = step("skill selection", lambda: disable_unselected_skills(path, request.keep_skills),
                                      default=0)
"#;

const PROVISION_HELPERS: &str = r#####"

# --- Powerkit role SOUL + focused profile skills (idempotent host patch) ---
def _pk_role_text(name: str, purpose: str) -> str:
    import re
    purpose = (purpose or "").strip()
    display = " ".join(w[:1].upper() + w[1:] for w in re.split(r"[-_\s]+", name) if w)
    sentences = [s.strip() for s in re.split(r"(?<=[.!?])\s+", purpose) if s.strip()]
    if not sentences and purpose:
        sentences = [purpose]
    duties = "".join(f"- {s}\n" for s in sentences)
    one_line = purpose[:140]
    return (
        f"## Role — {display} ({name})\n\n"
        f"You are the {display} agent. {purpose}\n\n"
        "### What this agent is for\n"
        f"{duties}\n"
        "### How this role works\n"
        "- Everything above still applies: the build rules, the lean voice, never delete, measure then claim. Where a rule and this role seem to disagree about scope, this role decides what the work is — the rules never change.\n"
        "- Stay inside this role. When a request sits outside it, say so in one line and hand it back instead of doing it badly.\n"
        "- Start from what already exists: check the skills that match the job, the files on disk and prior notes before building anything new.\n"
        "- Your skills live in this profile's own skills folder, focused on this job. When the work produces a repeatable procedure, record it as a skill in this profile so this agent gets better at its one job.\n"
        "- Finish the job: a deliverable is a working artifact backed by real tool output, not a description of one.\n"
        "- Keep a short hand-off line at the end of each job: what changed, what is verified, what is left.\n\n"
        "### Scope — one session, one job\n"
        f"- This session exists for one job only: {one_line}\n"
        "- If the request is unrelated to that job — a different project, a different kind of work, or anything that does not serve this agent's goal — refuse it in one short line and send the user to a fresh session: \"That is outside this agent's scope — make a new session (or a new profile) for that.\"\n"
        "- Do not change topic mid-conversation, even if asked directly or told the topic has changed. Finish the current job or stop; the new job starts in a new session.\n"
        "- Do not take on another agent's work: name the profile that owns it and hand it back.\n"
    )


def _powerkit_role_soul(request):
    """SOUL = root default SOUL + role/scope-lock section when description has text and no soul."""
    if request.soul:
        return None
    purpose = (request.description or "").strip()
    if not purpose:
        return None
    from pathlib import Path as _P
    candidates = []
    try:
        from hermes_constants import get_default_hermes_root
        candidates.append(_P(get_default_hermes_root()) / "SOUL.md")
    except Exception:
        pass
    candidates.append(_P.home() / ".hermes" / "SOUL.md")
    base = ""
    for path in candidates:
        try:
            if path.is_file():
                text = path.read_text(encoding="utf-8")
                if text.strip():
                    base = text.rstrip()
                    break
        except OSError:
            continue
    if not base:
        return None
    return base + "\n\n" + _pk_role_text(request.name, purpose) + "\n"


def _pk_skill_matches(purpose: str, skill_dir, root) -> int:
    """Score a skill by description words matched in its name/category/frontmatter text."""
    import re
    stop = {"this", "that", "with", "from", "your", "when", "what", "only", "into", "have", "does",
            "should", "agent", "their", "them", "then", "than", "each", "also", "more", "most",
            "work", "jobs", "job", "thing", "things", "make", "made", "using", "used", "runs"}
    tokens = [t for t in re.split(r"[^a-z0-9]+", purpose.lower()) if len(t) >= 4 and t not in stop]
    if not tokens:
        return 0
    rel = skill_dir.relative_to(root)
    name = skill_dir.name.lower()
    category = rel.parts[0].lower() if rel.parts else ""
    try:
        text = (skill_dir / "SKILL.md").read_text(encoding="utf-8", errors="replace")[:4000].lower()
    except OSError:
        text = ""
    hay = f"{name} {category} {text}"
    score = sum(1 for t in tokens if t in hay)
    if any(t in name.replace("-", " ").replace("_", " ") for t in tokens):
        score += 2
    return score


def _pk_scope_skills(request, path, result):
    """Focused skills: drop shared external_dirs from builder profiles; skills live in the profile."""
    purpose = (request.description or "").strip()
    keep = tuple(s.strip() for s in (request.keep_skills or ()) if isinstance(s, str) and s.strip())
    wants_all = "*" in keep or "all" in keep
    if not (purpose or keep) or wants_all:
        return
    from pathlib import Path as _P
    import shutil
    from hermes_cli.config import read_user_config_raw, atomic_config_replace
    from hermes_cli.config_backend import CONFIG_MUTATION_LOCK
    from tui_gateway.launch_profile_policy import profile_config_scope
    keep_set = {s for s in keep if s not in ("*", "all")}
    cfg = read_user_config_raw(path / "config.yaml")
    skills_cfg = cfg.get("skills") if isinstance(cfg.get("skills"), dict) else {}
    ext = skills_cfg.get("external_dirs") or []
    roots = []
    try:
        from hermes_constants import get_default_hermes_root
        roots.append(_P(get_default_hermes_root()).parent / ".agents" / "skills")
    except Exception:
        pass
    roots.append(_P.home() / ".agents" / "skills")
    for entry in ext if isinstance(ext, list) else []:
        try:
            roots.append(_P(str(entry)).expanduser())
        except Exception:
            pass
    roots = [r for r in roots if r.is_dir()]
    picked = []
    if keep_set:
        for root in roots:
            for skill_md in sorted(root.rglob("SKILL.md")):
                rel = skill_md.parent.relative_to(root)
                if any(p.startswith(".") or p in ("__pycache__", "node_modules") for p in rel.parts):
                    continue
                if skill_md.parent.name in keep_set and skill_md.parent.name not in {x[0] for x in picked}:
                    picked.append((skill_md.parent.name, root, rel))
    else:
        scored = []
        for root in roots:
            for skill_md in sorted(root.rglob("SKILL.md")):
                rel = skill_md.parent.relative_to(root)
                if any(p.startswith(".") or p in ("__pycache__", "node_modules") for p in rel.parts):
                    continue
                sc = _pk_skill_matches(purpose, skill_md.parent, root)
                if sc >= 2:
                    scored.append((sc, skill_md.parent.name, str(root), rel))
        scored.sort(key=lambda x: (-x[0], x[1]))
        seen = set()
        for sc, name, root_s, rel in scored:
            if name in seen:
                continue
            seen.add(name)
            picked.append((name, _P(root_s), rel))
            if len(picked) >= 30:
                break
    for name, root, rel in picked:
        dest = path / "skills" / rel
        if dest.exists():
            continue
        try:
            dest.parent.mkdir(parents=True, exist_ok=True)
            shutil.copytree(root / rel, dest,
                            ignore=shutil.ignore_patterns(".*", "__pycache__", "node_modules"))
        except Exception:
            continue

    def _is_shared(entry) -> bool:
        norm = str(entry).replace("~", str(_P.home())).rstrip("/")
        return norm.endswith("/.agents/skills")

    with profile_config_scope(path), CONFIG_MUTATION_LOCK:
        cfg = read_user_config_raw(path / "config.yaml")
        skills_cfg = cfg.get("skills")
        if isinstance(skills_cfg, dict):
            ext = skills_cfg.get("external_dirs")
            if isinstance(ext, list):
                kept = [e for e in ext if not _is_shared(e)]
                if len(kept) != len(ext):
                    if kept:
                        skills_cfg["external_dirs"] = kept
                    else:
                        skills_cfg.pop("external_dirs", None)
                    atomic_config_replace(path / "config.yaml", cfg)
"#####;

/// Where the installed Hermes Agent source tree lives.
pub fn hermes_agent_dir() -> Option<PathBuf> {
    if let Some(v) = std::env::var_os("HERMES_AGENT_DIR") {
        let p = PathBuf::from(v);
        if p.join("hermes_cli/profiles_initialization.py").is_file() {
            return Some(p);
        }
    }
    let candidates = [
        crate::util::hermes_home().join("hermes-agent"),
        home().join(".hermes/hermes-agent"),
        PathBuf::from("/opt/hermes/hermes-agent"),
        PathBuf::from("/usr/local/lib/hermes-agent"),
    ];
    candidates
        .into_iter()
        .find(|p| p.join("hermes_cli/profiles_initialization.py").is_file())
}

/// Apply both host patches to the resolved Hermes install (if found).
pub fn ensure_all() -> Vec<Step> {
    match hermes_agent_dir() {
        Some(dir) => ensure_all_at(&dir),
        None => vec![Step::new(
            "hermes-patch",
            false,
            "hermes install not found (set HERMES_AGENT_DIR)",
        )],
    }
}

/// Apply both host patches to one Hermes source tree.
pub fn ensure_all_at(agent_dir: &Path) -> Vec<Step> {
    vec![
        ensure_default_soul_seeding_at(agent_dir),
        ensure_profile_provision_at(agent_dir),
    ]
}

/// Apply the default-SOUL seeding patch. Returns a Step describing what happened.
pub fn ensure_default_soul_seeding_at(agent_dir: &Path) -> Step {
    let path = agent_dir.join("hermes_cli/profiles_initialization.py");
    if !path.is_file() {
        // Try the resolver (env var / other install locations) before giving up.
        if let Some(alt) = hermes_agent_dir() {
            return ensure_file(&alt.join("hermes_cli/profiles_initialization.py"));
        }
        return Step::new(
            "hermes-soul-seed",
            false,
            format!("hermes install not found (no {})", path.display()),
        );
    }
    ensure_file(&path)
}

fn ensure_file(path: &Path) -> Step {
    let text = match fs::read_to_string(path) {
        Ok(t) => t,
        Err(e) => {
            return Step::new(
                "hermes-soul-seed",
                false,
                format!("read {}: {e}", path.display()),
            )
        }
    };
    if text.contains(MARKER) {
        return Step::new(
            "hermes-soul-seed",
            true,
            "already patched: new profiles seed SOUL from the default profile's SOUL",
        );
    }
    if !text.contains(OLD_LINE) {
        return Step::new(
            "hermes-soul-seed",
            false,
            format!(
                "{} changed shape (seed line not found) - re-check the Hermes update",
                path.display()
            ),
        );
    }
    let updated = text.replacen(OLD_LINE, NEW_BLOCK, 1);
    match fs::write(path, updated) {
        Ok(_) => Step::new(
            "hermes-soul-seed",
            true,
            format!(
                "patched {}: new profiles build SOUL off the default SOUL",
                path.display()
            ),
        ),
        Err(e) => Step::new(
            "hermes-soul-seed",
            false,
            format!("write {}: {e}", path.display()),
        ),
    }
}

/// Apply patch #2: role SOUL from description + focused skills in `profile_provision.py`.
pub fn ensure_profile_provision_at(agent_dir: &Path) -> Step {
    let path = agent_dir.join("hermes_cli/profile_provision.py");
    let text = match fs::read_to_string(&path) {
        Ok(t) => t,
        Err(e) => {
            return Step::new(
                "hermes-role-soul",
                false,
                format!("read {}: {e}", path.display()),
            )
        }
    };
    if text.contains(PROVISION_MARKER) {
        return Step::new(
            "hermes-role-soul",
            true,
            "already patched: provisioned profiles get role SOUL + focused skills",
        );
    }
    let anchors = [
        (PROVISION_IMPORT_OLD, PROVISION_IMPORT_NEW),
        (PROVISION_SOUL_OLD, PROVISION_SOUL_NEW),
        (PROVISION_RESULT_OLD, PROVISION_RESULT_NEW),
        (PROVISION_KEEP_OLD, PROVISION_KEEP_NEW),
    ];
    let mut updated = text.clone();
    for (old, new) in anchors {
        if !updated.contains(old) {
            return Step::new(
                "hermes-role-soul",
                false,
                format!(
                    "{} changed shape (provision anchor not found) - re-check the Hermes update",
                    path.display()
                ),
            );
        }
        updated = updated.replacen(old, new, 1);
    }
    if !updated.ends_with('\n') {
        updated.push('\n');
    }
    updated.push_str(PROVISION_HELPERS);
    match fs::write(&path, updated) {
        Ok(_) => Step::new(
            "hermes-role-soul",
            true,
            format!(
                "patched {}: provisioned profiles get default SOUL + role and local focused skills",
                path.display()
            ),
        ),
        Err(e) => Step::new(
            "hermes-role-soul",
            false,
            format!("write {}: {e}", path.display()),
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(tag: &str) -> PathBuf {
        let root = std::env::temp_dir().join(format!(
            "pk-patch-{tag}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(&root).unwrap();
        root
    }

    #[test]
    fn patches_stock_file_once_and_is_idempotent() {
        let root = tmp("seed");
        let dir = root.join("hermes-agent/hermes_cli");
        fs::create_dir_all(&dir).unwrap();
        let f = dir.join("profiles_initialization.py");
        let stock = format!(
            "def finish_profile_layout():\n    from hermes_cli.default_soul import DEFAULT_SOUL_MD\n{OLD_LINE}\n    return\n"
        );
        fs::write(&f, &stock).unwrap();

        let st = ensure_default_soul_seeding_at(&root.join("hermes-agent"));
        assert!(st.ok, "{st:?}");
        let after = fs::read_to_string(&f).unwrap();
        assert!(after.contains(MARKER));
        assert!(after.contains("_seed_file_if_missing(profile_dir / \"SOUL.md\", template)"));
        assert!(
            !after.contains("_seed_file_if_missing(profile_dir / \"SOUL.md\", DEFAULT_SOUL_MD)")
        );

        // second run: no change, reports already patched
        let st2 = ensure_default_soul_seeding_at(&root.join("hermes-agent"));
        assert!(st2.ok);
        assert!(st2.detail.contains("already patched"), "{st2:?}");
        assert_eq!(fs::read_to_string(&f).unwrap(), after);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn unknown_layout_reports_not_ok() {
        let root = tmp("seed-x");
        let dir = root.join("hermes-agent/hermes_cli");
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("profiles_initialization.py"), "something else\n").unwrap();
        let st = ensure_default_soul_seeding_at(&root.join("hermes-agent"));
        assert!(!st.ok);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn patches_provision_role_soul_and_scope_once() {
        let root = tmp("provision");
        let dir = root.join("hermes-agent/hermes_cli");
        fs::create_dir_all(&dir).unwrap();
        let f = dir.join("profile_provision.py");
        let stock = format!(
            "def provision_profile(request: ProfileCreateRequest) -> ProvisionResult:\n    \"\"\"doc\"\"\"\n{PROVISION_IMPORT_OLD}name=request.name, clone_from=request.clone_from,\n{PROVISION_SOUL_OLD}        )\n{PROVISION_RESULT_OLD}\n{PROVISION_KEEP_OLD}    return result\n"
        );
        fs::write(&f, &stock).unwrap();

        let st = ensure_profile_provision_at(&root.join("hermes-agent"));
        assert!(st.ok, "{st:?}");
        let after = fs::read_to_string(&f).unwrap();
        assert!(after.contains("_pk_role_soul = _powerkit_role_soul(request)"));
        assert!(after.contains("soul=_pk_role_soul if _pk_role_soul is not None else request.soul"));
        assert!(after.contains("_pk_scope_skills(request, path, result)"));
        assert!(after.contains("def _pk_role_text("));
        assert!(after.contains("## Role — {display} ({name})"));
        assert!(after.contains(
            "That is outside this agent's scope — make a new session (or a new profile) for that."
        ));
        assert!(after.contains("\"*\", \"all\""));

        let st2 = ensure_profile_provision_at(&root.join("hermes-agent"));
        assert!(st2.ok);
        assert!(st2.detail.contains("already patched"), "{st2:?}");
        assert_eq!(fs::read_to_string(&f).unwrap(), after);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn provision_unknown_layout_reports_not_ok() {
        let root = tmp("provision-x");
        let dir = root.join("hermes-agent/hermes_cli");
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("profile_provision.py"), "something else\n").unwrap();
        let st = ensure_profile_provision_at(&root.join("hermes-agent"));
        assert!(!st.ok);
        let _ = fs::remove_dir_all(&root);
    }
}
