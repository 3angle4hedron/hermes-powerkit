"""Powerkit dashboard plugin — thin argv glue over the installed Rust binaries.

Mounted at /api/plugins/powerkit/. Every route validates a small allow-listed
input set, runs one fixed subcommand of hermes-powerkit / littlebit /
free-council with argv (never a shell), enforces a timeout and returns JSON.
No business logic lives here; the Rust binaries own it.
"""

from __future__ import annotations

import json
import re
import shutil
import subprocess
from pathlib import Path
from typing import Any

from fastapi import APIRouter, HTTPException

router = APIRouter()

BINARIES = ("hermes-powerkit", "littlebit", "lobby", "free-council")

TIMEOUT_FAST = 30
TIMEOUT_STATUS = 45
TIMEOUT_INGEST = 120
TIMEOUT_BUILD = 120
TIMEOUT_DISTILL = 180
TIMEOUT_TEACH = 180
TIMEOUT_SEATS = 180

MAX_OUTPUT_CHARS = 60000
MAX_JSON_BYTES = 2 * 1024 * 1024

_SLUG_RE = re.compile(r"^[a-z0-9][a-z0-9-]{0,63}$")
_PROFILE_RE = re.compile(r"^[a-z0-9][a-z0-9_-]{0,63}$")
_SEAT_RE = re.compile(r"^[A-Za-z0-9_.-]{1,32}=[^\s]{1,160}$")
_PACK_RE = re.compile(r"^[a-z0-9][a-z0-9-]{0,63}$")
_EFFORTS = ("auto", "low", "medium", "high")


def _home() -> Path:
    return Path.home()


def _lb_root() -> Path:
    return _home() / ".local" / "share" / "littlebit"


def _bin(name: str) -> str | None:
    """Resolve one allow-listed binary; request data can never pick a path."""
    if name not in BINARIES:
        return None
    found = shutil.which(name)
    if found:
        return found
    candidate = _home() / ".local" / "bin" / name
    return str(candidate) if candidate.is_file() else None


def _bad(detail: str) -> None:
    raise HTTPException(status_code=400, detail=detail)


def _slug(value: Any, field: str) -> str:
    if not isinstance(value, str):
        _bad(f"{field} must be a string")
    value = value.strip()
    if not _SLUG_RE.fullmatch(value):
        _bad(f"{field} must be a lowercase slug (a-z, 0-9, hyphen; max 64)")
    return value


def _profile(value: Any, field: str = "profile") -> str:
    if not isinstance(value, str):
        _bad(f"{field} must be a string")
    value = value.strip()
    if not _PROFILE_RE.fullmatch(value):
        _bad(f"{field} must match ^[a-z0-9_-]+$ (max 64)")
    return value


def _int_in(value: Any, field: str, lo: int, hi: int) -> int:
    if isinstance(value, bool) or not isinstance(value, int):
        _bad(f"{field} must be an integer")
    if value < lo or value > hi:
        _bad(f"{field} must be between {lo} and {hi}")
    return value


def _pack_list(value: Any, field: str = "packs", minimum: int = 2, maximum: int = 12) -> list[str]:
    if isinstance(value, str):
        raw = [part.strip() for part in value.split(",")]
    elif isinstance(value, list):
        raw = [part.strip() if isinstance(part, str) else "" for part in value]
    else:
        _bad(f"{field} must be a comma-separated string or a list")
    parts = [part for part in raw if part]
    if len(parts) < minimum or len(parts) > maximum:
        _bad(f"{field} needs between {minimum} and {maximum} pack ids")
    seen: list[str] = []
    for part in parts:
        if not _PACK_RE.fullmatch(part):
            _bad(f"invalid pack id in {field}: {part!r}")
        if part not in seen:
            seen.append(part)
    if len(seen) < minimum:
        _bad(f"{field} needs at least {minimum} distinct pack ids")
    return seen


def _seat_spec(value: Any) -> str:
    if not isinstance(value, str):
        _bad("each seat must be a string NAME=MODEL[:PORT]")
    value = value.strip()
    if not _SEAT_RE.fullmatch(value) or ".." in value:
        _bad(f"invalid seat spec {value!r}; use NAME=MODEL[:PORT] without spaces")
    return value


def _seat_list(value: Any) -> list[str]:
    if not isinstance(value, list) or not (1 <= len(value) <= 8):
        _bad("seats must be a list of 1 to 8 NAME=MODEL[:PORT] strings")
    return [_seat_spec(item) for item in value]


def _run(argv: list[str], timeout: int) -> dict[str, Any]:
    """Run one fixed argv list with no shell and a hard wall-clock timeout."""
    if not argv:
        return {"ok": False, "error": "empty command", "returncode": None, "stdout": "", "stderr": ""}
    try:
        cp = subprocess.run(
            argv,
            capture_output=True,
            text=True,
            timeout=timeout,
            shell=False,
            stdin=subprocess.DEVNULL,
        )
    except FileNotFoundError:
        return {"ok": False, "error": f"binary not installed: {argv[0]}", "returncode": None, "stdout": "", "stderr": ""}
    except subprocess.TimeoutExpired:
        return {"ok": False, "error": f"timed out after {timeout}s", "returncode": None, "stdout": "", "stderr": ""}
    except OSError as exc:
        return {"ok": False, "error": f"could not run {argv[0]}: {exc}", "returncode": None, "stdout": "", "stderr": ""}
    stdout = cp.stdout or ""
    stderr = cp.stderr or ""
    return {
        "ok": cp.returncode == 0,
        "returncode": cp.returncode,
        "stdout": stdout[:MAX_OUTPUT_CHARS],
        "stderr": stderr[:4000],
    }


def _run_bin(name: str, args: list[str], timeout: int) -> dict[str, Any]:
    binary = _bin(name)
    if binary is None:
        return {"ok": False, "error": f"binary not installed: {name}", "returncode": None, "stdout": "", "stderr": ""}
    return _run([binary, *args], timeout)


def _json_from(proc: dict[str, Any]) -> dict[str, Any]:
    """Return the command result plus parsed stdout when stdout is JSON."""
    if proc.get("ok"):
        text = (proc.get("stdout") or "").strip()
        if text:
            try:
                proc["json"] = json.loads(text)
            except (ValueError, TypeError):
                pass
    return proc


def _summary_text(proc: dict[str, Any]) -> str:
    out = (proc.get("stdout") or "").strip()
    err = (proc.get("stderr") or "").strip()
    if out and err:
        return out + "\n" + err
    return out or err or str(proc.get("error") or "")


def _read_json(path: Path) -> Any:
    try:
        if path.is_symlink() or not path.is_file():
            return None
        if path.stat().st_size > MAX_JSON_BYTES:
            return None
        return json.loads(path.read_text(encoding="utf-8-sig"))
    except (OSError, ValueError):
        return None


# --------------------------------------------------------------------------
# Status / doctor
# --------------------------------------------------------------------------


@router.get("/status")
def status() -> dict[str, Any]:
    proc = _run_bin("hermes-powerkit", ["stack-status", "--json"], TIMEOUT_STATUS)
    parsed = _json_from(proc)
    if proc.get("ok") and isinstance(parsed.get("json"), dict):
        return {"ok": True, "stack": parsed["json"]}
    return {
        "ok": False,
        "error": proc.get("error") or _summary_text(proc) or "stack-status failed",
        "stack": parsed.get("json"),
    }


@router.get("/doctor")
def doctor() -> dict[str, Any]:
    proc = _run_bin("hermes-powerkit", ["--yes", "doctor"], TIMEOUT_INGEST)
    return {"ok": bool(proc.get("ok")), "text": _summary_text(proc), "returncode": proc.get("returncode")}


# --------------------------------------------------------------------------
# Knowledge base
# --------------------------------------------------------------------------


@router.get("/knowledge")
def knowledge(cmd: str = "stats") -> dict[str, Any]:
    if cmd not in ("stats", "list"):
        _bad("cmd must be 'stats' or 'list'")
    proc = _run_bin("hermes-powerkit", ["knowledge", cmd], TIMEOUT_FAST)
    return {"ok": bool(proc.get("ok")), "cmd": cmd, "text": _summary_text(proc), "returncode": proc.get("returncode")}


@router.post("/knowledge/ingest")
def knowledge_ingest(payload: dict[str, Any] | None = None) -> dict[str, Any]:
    body = payload or {}
    max_docs = _int_in(body.get("max_docs", 50), "max_docs", 1, 500)
    proc = _run_bin("hermes-powerkit", ["knowledge", "ingest", "--max-docs", str(max_docs)], TIMEOUT_INGEST)
    return {
        "ok": bool(proc.get("ok")),
        "text": _summary_text(proc),
        "returncode": proc.get("returncode"),
        "max_docs": max_docs,
    }


# --------------------------------------------------------------------------
# Usage + tokens + subscriptions
# --------------------------------------------------------------------------


@router.get("/usage")
def usage() -> dict[str, Any]:
    report = _read_json(_home() / ".local" / "share" / "powerkit" / "usage-report.json")
    if isinstance(report, dict):
        return {"ok": True, "report": report}
    proc = _run_bin("hermes-powerkit", ["usage"], TIMEOUT_INGEST)
    return {
        "ok": False,
        "error": "usage-report.json not found" if proc.get("ok") else "usage-report.json not found and usage failed",
        "text": _summary_text(proc),
    }


@router.get("/tokens/status")
def tokens_status() -> dict[str, Any]:
    proc = _run_bin("hermes-powerkit", ["tokens", "status"], TIMEOUT_FAST)
    marker = _read_json(_home() / ".hermes" / "token-switch.json")
    return {
        "ok": bool(proc.get("ok")),
        "text": _summary_text(proc),
        "state": (marker or {}).get("state") if isinstance(marker, dict) else None,
        "marker": marker,
    }


@router.post("/tokens/on")
def tokens_on() -> dict[str, Any]:
    proc = _run_bin("hermes-powerkit", ["tokens", "on"], TIMEOUT_FAST)
    return {"ok": bool(proc.get("ok")), "text": _summary_text(proc), "returncode": proc.get("returncode")}


@router.post("/tokens/off")
def tokens_off() -> dict[str, Any]:
    proc = _run_bin("hermes-powerkit", ["tokens", "off"], TIMEOUT_FAST)
    return {"ok": bool(proc.get("ok")), "text": _summary_text(proc), "returncode": proc.get("returncode")}


@router.get("/subscriptions")
def subscriptions() -> dict[str, Any]:
    proc = _run_bin("hermes-powerkit", ["subscriptions", "list", "--json"], TIMEOUT_STATUS)
    parsed = _json_from(proc)
    if proc.get("ok") and isinstance(parsed.get("json"), list):
        return {"ok": True, "subscriptions": parsed["json"]}
    return {"ok": False, "error": proc.get("error") or _summary_text(proc), "text": _summary_text(proc)}


# --------------------------------------------------------------------------
# LittleBit: tiny models (packs, compounds, multi-seat, distill, teach)
# --------------------------------------------------------------------------


@router.get("/tiny-status")
def tiny_status() -> dict[str, Any]:
    root = str(_lb_root())
    compounds_proc = _json_from(_run_bin("littlebit", ["--root", root, "compound", "list", "--json"], TIMEOUT_STATUS))
    seats_proc = _json_from(_run_bin("littlebit", ["--root", root, "multi", "status", "--json"], TIMEOUT_STATUS))
    packs_proc = _json_from(_run_bin("littlebit", ["--root", root, "packs", "list"], TIMEOUT_STATUS))
    errors: list[str] = []
    for label, proc in (("compounds", compounds_proc), ("seats", seats_proc), ("packs", packs_proc)):
        if not proc.get("ok"):
            errors.append(f"{label}: {proc.get('error') or _summary_text(proc)}")
    compounds = (compounds_proc.get("json") or {}).get("compounds") if isinstance(compounds_proc.get("json"), dict) else []
    seats_doc = seats_proc.get("json") if isinstance(seats_proc.get("json"), dict) else {}
    packs_doc = packs_proc.get("json") if isinstance(packs_proc.get("json"), dict) else {}
    packs = packs_doc.get("packs") if isinstance(packs_doc, dict) and isinstance(packs_doc.get("packs"), list) else []
    return {
        "ok": not errors,
        "errors": errors,
        "compounds": compounds if isinstance(compounds, list) else [],
        "seats": seats_doc.get("seats", []) if isinstance(seats_doc, dict) else [],
        "seats_count": seats_doc.get("count", 0) if isinstance(seats_doc, dict) else 0,
        "seats_up": seats_doc.get("up_count", 0) if isinstance(seats_doc, dict) else 0,
        "state_file": seats_doc.get("state_file", "") if isinstance(seats_doc, dict) else "",
        "packs": packs,
        "packs_dir": packs_doc.get("packs_dir", str(_lb_root() / "packs")) if isinstance(packs_doc, dict) else str(_lb_root() / "packs"),
        "packs_count": len(packs),
    }


@router.get("/tiny/packs")
def tiny_packs() -> dict[str, Any]:
    root = str(_lb_root())
    proc = _json_from(_run_bin("littlebit", ["--root", root, "packs", "list"], TIMEOUT_STATUS))
    if proc.get("ok") and isinstance(proc.get("json"), dict):
        return {"ok": True, "packs": proc["json"].get("packs", []), "packs_dir": proc["json"].get("packs_dir", "")}
    return {"ok": False, "error": proc.get("error") or _summary_text(proc), "text": _summary_text(proc)}


@router.get("/tiny/verify")
def tiny_verify() -> dict[str, Any]:
    root = str(_lb_root())
    proc = _json_from(_run_bin("littlebit", ["--root", root, "packs", "verify"], TIMEOUT_INGEST))
    if proc.get("ok") and proc.get("json") is not None:
        doc = proc["json"]
        return {"ok": bool(doc.get("ok", True)) if isinstance(doc, dict) else proc.get("ok"), "report": doc}
    return {"ok": False, "error": proc.get("error") or _summary_text(proc), "text": _summary_text(proc)}


@router.get("/tiny/quant-estimate")
def tiny_quant_estimate(pack: str = "", bits: int = 4) -> dict[str, Any]:
    pack_id = _slug(pack, "pack")
    if bits not in (2, 3, 4, 5, 6, 8):
        _bad("bits must be one of 2, 3, 4, 5, 6, 8")
    root = str(_lb_root())
    proc = _json_from(
        _run_bin("littlebit", ["--root", root, "compound", "quant-estimate", pack_id, "--bits", str(bits), "--json"], TIMEOUT_FAST)
    )
    if proc.get("ok") and proc.get("json") is not None:
        return {"ok": True, "estimate": proc["json"]}
    return {"ok": False, "error": proc.get("error") or _summary_text(proc), "text": _summary_text(proc)}


@router.post("/tiny-compound")
def tiny_compound(payload: dict[str, Any] | None = None) -> dict[str, Any]:
    body = payload or {}
    name = _slug(body.get("name"), "name")
    packs = _pack_list(body.get("packs"), "packs", minimum=2, maximum=12)
    force = bool(body.get("force", False))
    argv = ["tiny", "compound", "--name", name, "--packs", ",".join(packs)]
    if force:
        argv.append("--force")
    proc = _run_bin("hermes-powerkit", argv, TIMEOUT_BUILD)
    return {"ok": bool(proc.get("ok")), "text": _summary_text(proc), "name": name, "packs": packs, "returncode": proc.get("returncode")}


@router.get("/tiny/seats")
def tiny_seats() -> dict[str, Any]:
    root = str(_lb_root())
    proc = _json_from(_run_bin("littlebit", ["--root", root, "multi", "status", "--json"], TIMEOUT_FAST))
    if proc.get("ok") and isinstance(proc.get("json"), dict):
        return {"ok": True, **proc["json"]}
    return {"ok": False, "error": proc.get("error") or _summary_text(proc)}


@router.post("/tiny/seats/plan")
def tiny_seats_plan(payload: dict[str, Any] | None = None) -> dict[str, Any]:
    body = payload or {}
    seats = _seat_list(body.get("seats"))
    root = str(_lb_root())
    argv = ["--root", root, "multi", "plan"]
    for seat in seats:
        argv += ["--seat", seat]
    if body.get("vram_mb") is not None:
        vram = _int_in(body.get("vram_mb"), "vram_mb", 256, 1048576)
        argv += ["--vram-mb", str(vram)]
    proc = _run_bin("littlebit", argv, TIMEOUT_FAST)
    return {"ok": bool(proc.get("ok")), "text": _summary_text(proc), "seats": seats, "returncode": proc.get("returncode")}


@router.post("/tiny/seats/start")
def tiny_seats_start(payload: dict[str, Any] | None = None) -> dict[str, Any]:
    body = payload or {}
    seats = _seat_list(body.get("seats"))
    root = str(_lb_root())
    argv = ["--root", root, "multi", "start"]
    for seat in seats:
        argv += ["--seat", seat]
    if body.get("vram_mb") is not None:
        vram = _int_in(body.get("vram_mb"), "vram_mb", 256, 1048576)
        argv += ["--vram-mb", str(vram)]
    if body.get("wait_ready") is not None:
        wait = _int_in(body.get("wait_ready"), "wait_ready", 0, 120)
        argv += ["--wait-ready", str(wait)]
    proc = _run_bin("littlebit", argv, TIMEOUT_SEATS)
    return {"ok": bool(proc.get("ok")), "text": _summary_text(proc), "seats": seats, "returncode": proc.get("returncode")}


@router.post("/tiny/seats/stop")
def tiny_seats_stop(payload: dict[str, Any] | None = None) -> dict[str, Any]:
    body = payload or {}
    name = body.get("name")
    root = str(_lb_root())
    argv = ["--root", root, "multi", "stop"]
    if name not in (None, ""):
        argv += ["--name", _slug(name, "name")]
    proc = _run_bin("littlebit", argv, TIMEOUT_FAST)
    return {"ok": bool(proc.get("ok")), "text": _summary_text(proc), "returncode": proc.get("returncode")}


@router.post("/tiny/distill")
def tiny_distill(payload: dict[str, Any] | None = None) -> dict[str, Any]:
    body = payload or {}
    name = _slug(body.get("name") or "distill-build", "name")
    scope = body.get("scope", "all")
    if scope not in ("all", "parts", "focused"):
        _bad("scope must be all, parts or focused")
    datasets = _home() / ".local" / "share" / "littlebit" / "datasets"
    try:
        datasets.mkdir(parents=True, exist_ok=True)
    except OSError as exc:
        raise HTTPException(status_code=500, detail=f"cannot create datasets dir: {exc}")
    out = datasets / f"{name}.jsonl"
    root = str(_lb_root())
    argv = ["--root", root, "distill", "build", "--out", str(out), "--scope", scope]
    if body.get("max_conversations") is not None:
        max_conv = _int_in(body.get("max_conversations"), "max_conversations", 1, 5000)
        argv += ["--max-conversations", str(max_conv)]
    if body.get("packs") not in (None, ""):
        packs = _pack_list(body.get("packs"), "packs", minimum=1, maximum=12)
        argv += ["--packs", ",".join(packs)]
    if body.get("skills") not in (None, ""):
        skills = _pack_list(body.get("skills"), "skills", minimum=1, maximum=64)
        argv += ["--skills", ",".join(skills)]
    proc = _run_bin("littlebit", argv, TIMEOUT_DISTILL)
    return {"ok": bool(proc.get("ok")), "text": _summary_text(proc), "out": str(out), "scope": scope, "returncode": proc.get("returncode")}


@router.post("/tiny/teach")
def tiny_teach(payload: dict[str, Any] | None = None) -> dict[str, Any]:
    body = payload or {}
    profile = _profile(body.get("profile"))
    profile_dir = _home() / ".hermes" / "profiles" / profile
    if not profile_dir.is_dir():
        _bad(f"profile not found: {profile}")
    root = str(_lb_root())
    proc = _run_bin("littlebit", ["--root", root, "packs", "from-profile", profile, "--force"], TIMEOUT_TEACH)
    return {"ok": bool(proc.get("ok")), "text": _summary_text(proc), "profile": profile, "returncode": proc.get("returncode")}


# --------------------------------------------------------------------------
# Free Council (also has its own first-class plugin tab)
# --------------------------------------------------------------------------


@router.get("/free-council/seats")
def powerkit_free_council_seats() -> dict[str, Any]:
    proc = _run_bin("free-council", ["seats", "list"], TIMEOUT_STATUS)
    seats = _read_json(_home() / ".hermes" / "free-council" / "seats.json")
    state = _read_json(_home() / ".hermes" / "free-council" / "state.json")
    if proc.get("ok") or isinstance(seats, list):
        return {
            "ok": True,
            "seats": seats if isinstance(seats, list) else [],
            "state": state if isinstance(state, dict) else {},
            "text": _summary_text(proc),
        }
    return {"ok": False, "error": proc.get("error") or _summary_text(proc), "text": _summary_text(proc)}


@router.post("/free-council/daily")
def powerkit_free_council_daily() -> dict[str, Any]:
    proc = _run_bin("free-council", ["daily"], TIMEOUT_STATUS * 2)
    return {"ok": bool(proc.get("ok")), "text": _summary_text(proc), "returncode": proc.get("returncode")}


@router.get("/free-council/daily")
def powerkit_free_council_daily_get() -> dict[str, Any]:
    return powerkit_free_council_daily()
