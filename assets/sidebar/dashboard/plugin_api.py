"""Sidebar plugin backend — one catalog of every Hermes screen.

GET /api/plugins/sidebar/items returns:

* every built-in desktop view from ``apps/desktop/src/app/routes.ts``
  (APP_ROUTES), grouped Workspace / Tools / System; and
* every page an installed desktop plugin registers through its
  ``ROUTES_AREA`` contribution, discovered by reading the plugin's JS source
  (``ROUTES_AREA`` / ``SIDEBAR_NAV_AREA`` regexes — no plugin code is executed).

Each item records whether the desktop sidebar ALREADY lists that path natively
(the core SIDEBAR_NAV rows or the plugin's own sidebar.nav contribution). The
desktop half (``desktop/plugin.js``) skips those, so the plugin only ADDS rows
and never duplicates an existing sidebar entry.

Read-only: this module scans files and returns JSON. It never writes.
"""

from __future__ import annotations

import json
import os
import re
from pathlib import Path
from typing import Any, Iterable

from fastapi import APIRouter

router = APIRouter()

PLUGIN_VERSION = "0.1.0"

GROUP_ORDER: tuple[str, ...] = ("workspace", "tools", "system")
GROUP_LABELS: dict[str, str] = {"workspace": "Workspace", "tools": "Tools", "system": "System"}

# Core sidebar rows already rendered by the desktop app
# (apps/desktop/src/app/chat/sidebar/nav-items.tsx — SIDEBAR_NAV).
NATIVE_CORE_NAV_PATHS: frozenset[str] = frozenset({"/capabilities", "/messaging", "/inbox", "/artifacts", "/cron"})

# Built-in desktop views. Paths mirror apps/desktop/src/app/routes.ts lines 20-34
# and the APP_ROUTES table (lines 81-97). Labels follow the official view titles.
BUILTIN_VIEWS: tuple[dict[str, str], ...] = (
    # Workspace — the daily surface.
    {"id": "chats", "label": "Chats", "path": "/", "codicon": "comment-discussion", "group": "workspace"},
    {"id": "inbox", "label": "Inbox", "path": "/inbox", "codicon": "inbox", "group": "workspace"},
    {"id": "agents", "label": "Agents", "path": "/agents", "codicon": "robot", "group": "workspace"},
    {"id": "connections", "label": "Connections", "path": "/connections", "codicon": "plug", "group": "workspace"},
    {"id": "artifacts", "label": "Artifacts", "path": "/artifacts", "codicon": "files", "group": "workspace"},
    {"id": "cron", "label": "Cron", "path": "/cron", "codicon": "watch", "group": "workspace"},
    # Tools — everything else the app carries.
    {"id": "command-center", "label": "Command center", "path": "/command-center", "codicon": "dashboard", "group": "tools"},
    {"id": "capabilities", "label": "Capabilities", "path": "/capabilities", "codicon": "symbol-misc", "group": "tools"},
    {"id": "messaging", "label": "Messaging", "path": "/messaging", "codicon": "comment", "group": "tools"},
    {"id": "webhooks", "label": "Webhooks", "path": "/webhooks", "codicon": "broadcast", "group": "tools"},
    {"id": "starmap", "label": "Starmap", "path": "/starmap", "codicon": "star-full", "group": "tools"},
    {"id": "session-import", "label": "Session import", "path": "/session-import", "codicon": "cloud-download", "group": "tools"},
    # System — configuration and diagnostics.
    {"id": "profiles", "label": "Profiles", "path": "/profiles", "codicon": "account", "group": "system"},
    {"id": "settings", "label": "Settings", "path": "/settings", "codicon": "gear", "group": "system"},
    {"id": "design-system", "label": "Design system", "path": "/design-system", "codicon": "symbol-color", "group": "system"},
)

# Presentation defaults for known installed plugins (folder name -> metadata).
# Any plugin can override via its dashboard/manifest.json "sidebar" object:
#   "sidebar": {"group": "workspace|tools|system", "label": "...", "codicon": "...", "order": 10, "hidden": true}
KNOWN_PLUGINS: dict[str, dict[str, Any]] = {
    "lobby": {"label": "Lobby", "codicon": "organization", "group": "workspace", "order": 10},
    "free-council": {"label": "Free Council", "codicon": "sparkle", "group": "tools"},
    "powerkit": {"label": "Powerkit", "codicon": "zap", "group": "tools"},
    "kanban": {"label": "Kanban", "codicon": "project", "group": "tools"},
    "council": {"label": "Council", "codicon": "law", "group": "tools"},
    "hermes-council": {"label": "Council", "codicon": "law", "group": "tools"},
    "hermes-crm": {"label": "Hermes CRM", "codicon": "table", "group": "tools"},
    "hermes-security": {"label": "Hermes Security", "codicon": "shield", "group": "tools"},
    "security": {"label": "Security", "codicon": "shield", "group": "tools"},
    "memory-wiki": {"label": "Memory Wiki", "codicon": "book", "group": "tools"},
    "design-review": {"label": "Design Review", "codicon": "paintcan", "group": "tools"},
    "claude-ref": {"label": "Claude Ref", "codicon": "book", "group": "tools"},
    "host-exec": {"label": "Host Exec", "codicon": "terminal", "group": "tools"},
    "powerkit-hub": {"label": "Powerkit Hub", "codicon": "broadcast", "group": "tools"},
    "privacy-shield": {"label": "Privacy Shield", "codicon": "shield", "group": "tools"},
    "one-stack": {"label": "One Stack", "codicon": "layers", "group": "tools"},
}

_ACRONYMS = {"crm": "CRM", "ai": "AI", "qa": "QA", "ui": "UI", "api": "API"}

_PATH_RE = re.compile(r"^/[A-Za-z0-9][A-Za-z0-9._-]*$")
_ROUTES_RE = re.compile(r"ROUTES_AREA[\s\S]{0,500}?path\s*:\s*['\"]([^'\"]+)['\"]")
_NAV_RE = re.compile(r"SIDEBAR_NAV_AREA[\s\S]{0,500}?path\s*:\s*['\"]([^'\"]+)['\"]")

BUILTIN_PATHS: frozenset[str] = frozenset(item["path"] for item in BUILTIN_VIEWS)


# --------------------------------------------------------------------------- homes


def default_homes() -> list[Path]:
    """Hermes homes to scan: the process home, the default root, and ~/.hermes."""
    homes: list[Path] = []
    env = os.environ.get("HERMES_HOME", "").strip()
    if env:
        homes.append(Path(env))
    try:  # present in the gateway process (hermes-agent on sys.path)
        from hermes_constants import get_default_hermes_root, get_process_hermes_home

        for getter in (get_process_hermes_home, get_default_hermes_root):
            try:
                homes.append(Path(getter()))
            except Exception:
                pass
    except Exception:
        pass
    homes.append(Path.home() / ".hermes")
    out: list[Path] = []
    seen: set[str] = set()
    for home in homes:
        try:
            resolved = home.expanduser().resolve()
        except OSError:
            resolved = home.expanduser()
        key = str(resolved)
        if key not in seen:
            seen.add(key)
            out.append(resolved)
    return out


# ------------------------------------------------------------------ source scans


def _title(name: str) -> str:
    words = [w for w in re.split(r"[-_\s]+", name) if w]
    return " ".join(_ACRONYMS.get(w.lower(), w.capitalize()) for w in words) or name


def iter_plugin_sources(home: Path) -> Iterable[tuple[Path, Path, str]]:
    """Yield ``(plugin_dir, plugin_js, origin)`` for installed desktop plugins.

    Origin is ``unified`` (``plugins/<pkg>/desktop/plugin.js`` — one category
    level allowed, matching the Python plugin loader), ``unified-root``
    (``plugins/<pkg>/plugin.js`` beside a manifest), ``desktop``
    (``desktop-plugins/<name>/plugin.js``) or ``bundled``
    (``hermes-agent/apps/desktop/src/plugins/<name>/plugin.{tsx,ts,js}``).
    """
    plugins_root = home / "plugins"
    if plugins_root.is_dir():
        for js in sorted(plugins_root.glob("*/desktop/plugin.js")):
            yield js.parent.parent, js, "unified"
        for js in sorted(plugins_root.glob("*/*/desktop/plugin.js")):
            yield js.parent.parent, js, "unified"
        for js in sorted(plugins_root.glob("*/plugin.js")):
            pkg = js.parent
            if (pkg / "plugin.yaml").is_file() or (pkg / "plugin.yml").is_file() or (pkg / "plugin.json").is_file():
                yield pkg, js, "unified-root"

    desktop_root = home / "desktop-plugins"
    if desktop_root.is_dir():
        for js in sorted(desktop_root.glob("*/plugin.js")):
            yield js.parent, js, "desktop"

    bundled = home / "hermes-agent" / "apps" / "desktop" / "src" / "plugins"
    if bundled.is_dir():
        for folder in sorted(bundled.iterdir()):
            if not folder.is_dir():
                continue
            for name in ("plugin.tsx", "plugin.ts", "plugin.js"):
                candidate = folder / name
                if candidate.is_file():
                    yield folder, candidate, "bundled"
                    break


def extract_routes(source: str) -> list[str]:
    """Route paths a plugin.js/tsx registers in its ROUTES_AREA contribution."""
    out: list[str] = []
    for raw in _ROUTES_RE.findall(source):
        if _PATH_RE.match(raw) and raw not in out:
            out.append(raw)
    return out


def extract_nav_paths(source: str) -> set[str]:
    """Paths a plugin already contributes to SIDEBAR_NAV_AREA itself."""
    return {raw for raw in _NAV_RE.findall(source) if _PATH_RE.match(raw)}


def _read_manifest(plugin_dir: Path, home: Path, origin: str) -> dict[str, Any]:
    """The plugin's dashboard manifest, wherever it sits for this layout."""
    candidates: list[Path] = [plugin_dir / "dashboard" / "manifest.json"]
    if origin == "desktop":
        name = plugin_dir.name
        candidates.append(home / "plugins" / name / "dashboard" / "manifest.json")
        candidates.extend(sorted((home / "plugins").glob(f"*/{name}/dashboard/manifest.json")))
    elif origin == "bundled":
        # Bundled plugins have no dashboard manifest.
        candidates = []
    for path in candidates:
        try:
            text = path.read_text(encoding="utf-8-sig")
            data = json.loads(text)
        except (OSError, ValueError):
            continue
        if isinstance(data, dict):
            return data
    return {}


def _relative_source(js: Path, home: Path) -> str:
    try:
        return js.relative_to(home).as_posix()
    except ValueError:
        return js.as_posix()


def _manifest_sidebar_meta(manifest: dict[str, Any]) -> dict[str, Any]:
    raw = manifest.get("sidebar")
    if not isinstance(raw, dict):
        return {}
    meta: dict[str, Any] = {}
    if raw.get("group") in GROUP_ORDER:
        meta["group"] = raw["group"]
    if isinstance(raw.get("label"), str) and raw["label"].strip():
        meta["label"] = raw["label"].strip()
    if isinstance(raw.get("codicon"), str) and raw["codicon"].strip():
        meta["codicon"] = raw["codicon"].strip()
    if isinstance(raw.get("order"), (int, float)) and not isinstance(raw.get("order"), bool):
        meta["order"] = int(raw["order"])
    if raw.get("hidden") is True:
        meta["hidden"] = True
    return meta


# ------------------------------------------------------------------- discovery


def discover_plugin_items(homes: list[Path]) -> list[dict[str, Any]]:
    """Every page registered by an installed desktop plugin, de-duped by path."""
    items: list[dict[str, Any]] = []
    seen_paths: set[str] = set(BUILTIN_PATHS)

    for home in homes:
        for plugin_dir, js, origin in iter_plugin_sources(home):
            if plugin_dir.name == "sidebar":  # never list the sidebar plugin itself
                continue
            try:
                source = js.read_text(encoding="utf-8", errors="replace")
            except OSError:
                continue
            routes = extract_routes(source)
            if not routes:
                continue
            nav_paths = extract_nav_paths(source)
            manifest = _read_manifest(plugin_dir, home, origin)
            known = KNOWN_PLUGINS.get(plugin_dir.name, {})
            meta = {**known, **_manifest_sidebar_meta(manifest)}
            if meta.get("hidden") is True:
                continue

            label = meta.get("label") or (manifest.get("label") if isinstance(manifest.get("label"), str) else "") or _title(plugin_dir.name)
            codicon = meta.get("codicon") or "plug"
            group = meta.get("group") if meta.get("group") in GROUP_ORDER else "tools"
            plugin_order = meta.get("order")

            primary = routes[0]
            tab = manifest.get("tab") if isinstance(manifest.get("tab"), dict) else {}
            tab_path = tab.get("path") if isinstance(tab.get("path"), str) else None
            if tab_path in routes:
                primary = tab_path

            for path in routes:
                if path in seen_paths:
                    continue
                seen_paths.add(path)
                display = label if path == primary else f"{label} · {_title(path.strip('/').replace('/', '-'))}"
                item: dict[str, Any] = {
                    "id": f"plugin:{plugin_dir.name}:{path.strip('/').replace('/', '-') or 'root'}",
                    "kind": "plugin",
                    "label": display,
                    "path": path,
                    "codicon": codicon,
                    "group": group,
                    "native_nav": path in nav_paths,
                    "plugin": plugin_dir.name,
                    "origin": origin,
                    "source": _relative_source(js, home),
                }
                if plugin_order is not None:
                    item["plugin_order"] = plugin_order
                items.append(item)
    return items


def _builtin_items() -> list[dict[str, Any]]:
    items: list[dict[str, Any]] = []
    for index, view in enumerate(BUILTIN_VIEWS):
        items.append(
            {
                "id": f"builtin:{view['id']}",
                "kind": "builtin",
                "label": view["label"],
                "path": view["path"],
                "codicon": view["codicon"],
                "group": view["group"],
                "native_nav": view["path"] in NATIVE_CORE_NAV_PATHS,
                "plugin": None,
                "origin": "core",
                "source": "apps/desktop/src/app/routes.ts",
                "plugin_order": index,
            }
        )
    return items


def build_catalog(homes: Iterable[Path] | None = None) -> dict[str, Any]:
    """The JSON payload served at GET /api/plugins/sidebar/items."""
    roots = [Path(h) for h in homes] if homes is not None else default_homes()
    builtins = _builtin_items()
    plugins = discover_plugin_items(roots)
    every = builtins + plugins

    groups: list[dict[str, Any]] = []
    flat: list[dict[str, Any]] = []
    counts: dict[str, int] = {}
    for group in GROUP_ORDER:
        members = [item for item in every if item["group"] == group]
        members.sort(
            key=lambda item: (
                0 if item["kind"] == "builtin" else 1,
                item.get("plugin_order", 1000),
                item["label"].lower(),
                item["path"],
            )
        )
        for index, item in enumerate(members):
            item["order"] = GROUP_ORDER.index(group) * 1000 + index * 10
        groups.append({"id": group, "label": GROUP_LABELS[group], "items": members})
        flat.extend(members)
        counts[group] = len(members)
    counts["total"] = len(flat)
    counts["native_nav"] = sum(1 for item in flat if item["native_nav"])
    counts["added"] = counts["total"] - counts["native_nav"]

    return {
        "plugin": "sidebar",
        "version": PLUGIN_VERSION,
        "groups": groups,
        "items": flat,
        "counts": counts,
        "native_core_nav_paths": sorted(NATIVE_CORE_NAV_PATHS),
    }


# ---------------------------------------------------------------------- routes


@router.get("/items")
def list_items() -> dict[str, Any]:
    """Every built-in Hermes view + every installed plugin page, grouped."""
    return build_catalog()
