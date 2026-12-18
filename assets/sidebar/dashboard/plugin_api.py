"""Sidebar plugin backend — one catalog of every Hermes screen.

GET /api/plugins/sidebar/items returns:

* every built-in desktop view from ``apps/desktop/src/app/routes.ts``
  (APP_ROUTES), grouped Workspace / Tools / System; and
* ONE entry for EVERY installed plugin that declares a screen — a
  ``dashboard/manifest.json`` (name / label / tab route / sidebar nav) or a
  desktop ``plugin.js`` with a ``ROUTES_AREA`` / ``SIDEBAR_NAV_AREA``
  contribution. Discovery reads plugin files (``ROUTES_AREA`` /
  ``SIDEBAR_NAV_AREA`` contributions, simple ``const PATH = '/x'`` aliases and
  the manifest's ``tab.path`` / ``sidebar.path`` / ``nav`` / ``route``); no
  plugin code is executed.

A plugin screen declared without a route (a manifest whose ``tab`` has no
``path``) falls back to ``/<plugin-name>`` so no installed plugin page is
missing from the sidebar. A plugin with neither a dashboard manifest nor a
desktop routes/nav declaration (an agent-only tool plugin) is not a screen and
is not listed.

Each item records whether the desktop sidebar ALREADY lists that path natively
(the core SIDEBAR_NAV rows or the plugin's own sidebar.nav contribution). The
desktop half (``desktop-plugins/sidebar/plugin.js``) skips those, so the plugin
only ADDS rows and never duplicates an existing sidebar entry.

Plugin manifest contract (``dashboard/manifest.json``)::

    "sidebar": {
      "group": "workspace | tools | system",   # band
      "category": "builds",                    # optional section inside the band
      "icon": "zap",                           # codicon (legacy alias: codicon)
      "panel": "main | right",                 # right = opens a right-panel tab
      "label": "Build Lab",
      "badge": 3,                              # optional row badge (number or short text)
      "order": 10,                             # optional within-band order
      "hidden": false                          # optional: omit from the sidebar
    }

Every item carries ``group``, ``category``, ``panel``, ``codicon`` and an
optional ``badge`` so the desktop sidebar can group/collapse sections and open
``panel: "right"`` pages in the inspector instead of the main view.

The catalog is merged with the built-ins, de-duplicated by path (a built-in
always wins) and sorted by group then plugin order then label. GET is served
from a cache keyed on the on-disk signature (installed plugin folders,
manifests and desktop plugin files); ``POST /refresh`` drops the cache and
rescans immediately.

Read-only: this module scans files and returns JSON. It never writes.
"""

from __future__ import annotations

import copy
import json
import os
import re
import threading
from pathlib import Path
from typing import Any, Iterable

from fastapi import APIRouter

router = APIRouter()

PLUGIN_VERSION = "0.2.0"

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
# `area: ROUTES_AREA` / `area: SIDEBAR_NAV_AREA` (or the literal area names).
_ROUTES_AREA_RE = re.compile(r"area\s*:\s*(?:ROUTES_AREA|['\"]routes['\"])")
_NAV_AREA_RE = re.compile(r"area\s*:\s*(?:SIDEBAR_NAV_AREA|['\"]sidebar\.nav['\"])")
# A string constant that holds a route: `const PATH = '/design'`.
_PATH_CONST_RE = re.compile(r"\b(?:const|let|var)\s+([A-Za-z_$][\w$]*)\s*=\s*(['\"])(/[^'\"]*)\2")
# `path: '/x'` or `path: PATH` inside a contribution object.
_PATH_VALUE_RE = re.compile(r"\bpath\s*:\s*(?:['\"]([^'\"]+)['\"]|([A-Za-z_$][\w$]*))")
_MANIFEST_FILES = ("plugin.yaml", "plugin.yml", "plugin.json")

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


def _slug(name: str) -> str:
    return re.sub(r"[^a-z0-9]+", "-", name.lower()).strip("-") or "plugin"


def _looks_like_plugin(path: Path) -> bool:
    """True when ``path`` is an installed plugin folder (manifest or UI half)."""
    if not path.is_dir() or path.name.startswith("."):
        return False
    return (
        any((path / name).is_file() for name in _MANIFEST_FILES)
        or (path / "dashboard" / "manifest.json").is_file()
        or (path / "desktop" / "plugin.js").is_file()
        or (path / "plugin.js").is_file()
    )


def iter_plugin_dirs(home: Path) -> Iterable[tuple[Path, str]]:
    """Yield ``(plugin_dir, origin)`` for every installed plugin folder.

    Origin is ``unified`` (``plugins/<pkg>/`` or one category level deeper,
    matching the Python plugin loader) or ``desktop``
    (``desktop-plugins/<name>/``). A category folder with no manifest of its
    own is walked one level for its plugins.
    """
    plugins_root = home / "plugins"
    if plugins_root.is_dir():
        for child in sorted(plugins_root.iterdir()):
            if not child.is_dir() or child.name.startswith("."):
                continue
            if _looks_like_plugin(child):
                yield child, "unified"
            for nested in sorted(child.iterdir()):
                if nested.is_dir() and _looks_like_plugin(nested):
                    yield nested, "unified"

    desktop_root = home / "desktop-plugins"
    if desktop_root.is_dir():
        for child in sorted(desktop_root.iterdir()):
            if not child.is_dir() or child.name.startswith("."):
                continue
            if (child / "plugin.js").is_file():
                yield child, "desktop"


def iter_plugin_sources(home: Path) -> Iterable[tuple[Path, Path, str]]:
    """Yield ``(plugin_dir, plugin_js, origin)`` for installed desktop plugins.

    Origin is ``unified`` (``plugins/<pkg>/desktop/plugin.js`` — one category
    level allowed, matching the Python plugin loader), ``unified-root``
    (``plugins/<pkg>/plugin.js`` beside a manifest), ``desktop``
    (``desktop-plugins/<name>/plugin.js``) or ``bundled``
    (``hermes-agent/apps/desktop/src/plugins/<name>/plugin.{tsx,ts,js}``).
    """
    for plugin_dir, origin in iter_plugin_dirs(home):
        js = _desktop_js(plugin_dir, origin)
        if js is None:
            continue
        yield plugin_dir, js, ("unified-root" if origin == "unified" and js.parent == plugin_dir else origin)

    for folder, js in iter_bundled_plugins(home):
        yield folder, js, "bundled"


def iter_bundled_plugins(home: Path) -> Iterable[tuple[Path, Path]]:
    """Yield ``(folder, entry_file)`` for bundled desktop plugins."""
    bundled = home / "hermes-agent" / "apps" / "desktop" / "src" / "plugins"
    if not bundled.is_dir():
        return
    for folder in sorted(bundled.iterdir()):
        if not folder.is_dir():
            continue
        for name in ("plugin.tsx", "plugin.ts", "plugin.js"):
            candidate = folder / name
            if candidate.is_file():
                yield folder, candidate
                break


def _desktop_js(plugin_dir: Path, origin: str) -> Path | None:
    """The plugin's desktop half, wherever its layout puts it."""
    candidates: list[Path] = []
    if origin == "desktop":
        candidates.append(plugin_dir / "plugin.js")
    candidates.append(plugin_dir / "desktop" / "plugin.js")
    if origin != "desktop":
        candidates.append(plugin_dir / "plugin.js")
    for candidate in candidates:
        if candidate.is_file():
            return candidate
    return None


def _path_aliases(source: str) -> dict[str, str]:
    """Simple string constants holding a route path: ``const PATH = '/design'``."""
    aliases: dict[str, str] = {}
    for name, _quote, value in _PATH_CONST_RE.findall(source):
        if _PATH_RE.match(value) and name not in aliases:
            aliases[name] = value
    return aliases


def _enclosing_object(source: str, pos: int) -> str | None:
    """The ``{...}`` object literal that contains ``pos`` (brace-balanced)."""
    depth = 0
    start: int | None = None
    i = pos
    while i >= 0:
        char = source[i]
        if char == "}":
            depth += 1
        elif char == "{":
            if depth == 0:
                start = i
                break
            depth -= 1
        i -= 1
    if start is None:
        return None
    depth = 0
    j = start
    while j < len(source):
        char = source[j]
        if char == "{":
            depth += 1
        elif char == "}":
            depth -= 1
            if depth == 0:
                return source[start : j + 1]
        j += 1
    return None


def _paths_in_area(source: str, area_re: re.Pattern[str]) -> list[str]:
    """Route paths declared by contributions of one area in a plugin source."""
    aliases = _path_aliases(source)
    out: list[str] = []
    for match in area_re.finditer(source):
        block = _enclosing_object(source, match.start())
        if block is None or len(block) > 4000:
            continue
        for literal, ident in _PATH_VALUE_RE.findall(block):
            value = literal or aliases.get(ident, "")
            if value and _PATH_RE.match(value) and value not in out:
                out.append(value)
    return out


def extract_routes(source: str) -> list[str]:
    """Route paths a plugin.js/tsx registers in its ROUTES_AREA contribution."""
    return _paths_in_area(source, _ROUTES_AREA_RE)


def extract_nav_paths(source: str) -> set[str]:
    """Paths a plugin already contributes to SIDEBAR_NAV_AREA itself."""
    return set(_paths_in_area(source, _NAV_AREA_RE))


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


def _manifest_file(plugin_dir: Path, home: Path, origin: str) -> Path | None:
    """The dashboard manifest path for this plugin, when one exists."""
    candidates: list[Path] = [plugin_dir / "dashboard" / "manifest.json"]
    if origin == "desktop":
        name = plugin_dir.name
        candidates.append(home / "plugins" / name / "dashboard" / "manifest.json")
        candidates.extend(sorted((home / "plugins").glob(f"*/{name}/dashboard/manifest.json")))
    for path in candidates:
        if path.is_file():
            return path
    return None


def _plugin_label(plugin_dir: Path) -> str:
    """Best-effort label from plugin.yaml / plugin.yml / plugin.json."""
    yaml = plugin_dir / "plugin.yaml"
    if not yaml.is_file():
        yaml = plugin_dir / "plugin.yml"
    if yaml.is_file():
        try:
            for line in yaml.read_text(encoding="utf-8", errors="replace").splitlines():
                if line.startswith("label:"):
                    value = line.split(":", 1)[1].strip().strip("\"'")
                    if value:
                        return value
        except OSError:
            pass
    data_file = plugin_dir / "plugin.json"
    if data_file.is_file():
        try:
            data = json.loads(data_file.read_text(encoding="utf-8-sig"))
        except (OSError, ValueError):
            data = {}
        if isinstance(data, dict):
            for key in ("label", "displayName", "name"):
                value = data.get(key)
                if isinstance(value, str) and value.strip():
                    return value.strip()
    return ""


def _relative_source(path: Path, home: Path) -> str:
    try:
        return path.relative_to(home).as_posix()
    except ValueError:
        return path.as_posix()


def _manifest_sidebar_meta(manifest: dict[str, Any]) -> dict[str, Any]:
    raw = manifest.get("sidebar")
    if not isinstance(raw, dict):
        return {}
    meta: dict[str, Any] = {}
    if raw.get("group") in GROUP_ORDER:
        meta["group"] = raw["group"]
    if isinstance(raw.get("category"), str) and raw["category"].strip():
        meta["category"] = raw["category"].strip().lower()
    if isinstance(raw.get("label"), str) and raw["label"].strip():
        meta["label"] = raw["label"].strip()
    for icon_key in ("icon", "codicon"):
        icon = raw.get(icon_key)
        if isinstance(icon, str) and icon.strip():
            meta["codicon"] = icon.strip()
            break
    if raw.get("panel") in ("main", "right"):
        meta["panel"] = raw["panel"]
    badge = raw.get("badge")
    if isinstance(badge, (int, float, str)) and not isinstance(badge, bool) and str(badge).strip():
        meta["badge"] = badge if isinstance(badge, str) else int(badge)
    if isinstance(raw.get("order"), (int, float)) and not isinstance(raw.get("order"), bool):
        meta["order"] = int(raw["order"])
    if raw.get("hidden") is True:
        meta["hidden"] = True
    return meta


def _manifest_routes(manifest: dict[str, Any], name: str) -> list[str]:
    """Routes a dashboard manifest declares: tab.path / sidebar.path / nav / route.

    A manifest with no route at all falls back to ``/<plugin-name>`` so every
    installed plugin screen still has a sidebar entry.
    """
    paths: list[str] = []

    def add(value: Any) -> None:
        if isinstance(value, str) and _PATH_RE.match(value) and value not in paths:
            paths.append(value)

    tab = manifest.get("tab")
    if isinstance(tab, dict):
        add(tab.get("path"))
    sidebar = manifest.get("sidebar")
    if isinstance(sidebar, dict):
        add(sidebar.get("path"))
        add(sidebar.get("route"))
    nav = manifest.get("nav")
    if isinstance(nav, dict):
        add(nav.get("path"))
    elif isinstance(nav, list):
        for entry in nav:
            if isinstance(entry, dict):
                add(entry.get("path"))
    add(manifest.get("route"))
    add(manifest.get("path"))
    routes = manifest.get("routes")
    if isinstance(routes, list):
        for entry in routes:
            add(entry if isinstance(entry, str) else entry.get("path") if isinstance(entry, dict) else None)
    if manifest and not paths:
        add("/" + _slug(name))
    return paths


# ------------------------------------------------------------------- discovery


def discover_plugin_items(homes: list[Path]) -> list[dict[str, Any]]:
    """Every installed plugin screen, de-duped by path (a built-in wins)."""
    items: list[dict[str, Any]] = []
    seen_paths: set[str] = set(BUILTIN_PATHS)
    seen_plugins: set[str] = set()

    for home in homes:
        # 1) Installed plugin folders: unified packages then desktop-only.
        for plugin_dir, origin in iter_plugin_dirs(home):
            name = plugin_dir.name
            if name == "sidebar":  # never list the sidebar plugin itself
                continue
            if name in seen_plugins:
                continue
            manifest_file = _manifest_file(plugin_dir, home, origin)
            manifest = _read_manifest(plugin_dir, home, origin)
            js = _desktop_js(plugin_dir, origin)
            if manifest_file is None and js is None:
                continue

            source = ""
            js_routes: list[str] = []
            nav_paths: set[str] = set()
            if js is not None:
                try:
                    source = js.read_text(encoding="utf-8", errors="replace")
                except OSError:
                    source = ""
                js_routes = extract_routes(source)
                nav_paths = extract_nav_paths(source)

            if js_routes:
                routes, declared_by, source_path = js_routes, "desktop", js
            elif nav_paths:
                routes, declared_by, source_path = sorted(nav_paths), "desktop", js
            else:
                routes = _manifest_routes(manifest, name)
                declared_by, source_path = "manifest", (manifest_file or js)
            if not routes or source_path is None:
                continue  # no screen: neither a manifest route nor a routes/nav contribution

            meta = {**KNOWN_PLUGINS.get(name, {}), **_manifest_sidebar_meta(manifest)}
            if meta.get("hidden") is True:
                continue
            seen_plugins.add(name)

            manifest_label = manifest.get("label") if isinstance(manifest.get("label"), str) else ""
            label = meta.get("label") or manifest_label or _plugin_label(plugin_dir) or _title(name)
            codicon = meta.get("codicon") or "plug"
            group = meta.get("group") if meta.get("group") in GROUP_ORDER else "tools"
            category = meta.get("category") or group
            panel = meta.get("panel") or "main"
            badge = meta.get("badge")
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
                    "id": f"plugin:{name}:{path.strip('/').replace('/', '-') or 'root'}",
                    "kind": "plugin",
                    "label": display,
                    "path": path,
                    "codicon": codicon,
                    "group": group,
                    "category": category,
                    "panel": panel,
                    "native_nav": path in nav_paths or path in NATIVE_CORE_NAV_PATHS,
                    "plugin": name,
                    "origin": origin,
                    "declared_by": declared_by,
                    "source": _relative_source(source_path, home),
                }
                if badge is not None:
                    item["badge"] = badge
                if plugin_order is not None:
                    item["plugin_order"] = plugin_order
                items.append(item)

        # 2) Bundled desktop plugins (hermes-agent source).
        for folder, js in iter_bundled_plugins(home):
            name = folder.name
            if name in seen_plugins or name == "sidebar":
                continue
            try:
                source = js.read_text(encoding="utf-8", errors="replace")
            except OSError:
                continue
            routes = extract_routes(source)
            if not routes:
                continue
            nav_paths = extract_nav_paths(source)
            meta = dict(KNOWN_PLUGINS.get(name, {}))
            if meta.get("hidden") is True:
                continue
            seen_plugins.add(name)
            label = meta.get("label") or _title(name)
            codicon = meta.get("codicon") or "plug"
            group = meta.get("group") if meta.get("group") in GROUP_ORDER else "tools"
            category = meta.get("category") or group
            plugin_order = meta.get("order")
            for path in routes:
                if path in seen_paths:
                    continue
                seen_paths.add(path)
                display = label if path == routes[0] else f"{label} · {_title(path.strip('/').replace('/', '-'))}"
                item = {
                    "id": f"plugin:{name}:{path.strip('/').replace('/', '-') or 'root'}",
                    "kind": "plugin",
                    "label": display,
                    "path": path,
                    "codicon": codicon,
                    "group": group,
                    "category": category,
                    "panel": "main",
                    "native_nav": path in nav_paths or path in NATIVE_CORE_NAV_PATHS,
                    "plugin": name,
                    "origin": "bundled",
                    "declared_by": "bundled",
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


# ----------------------------------------------------------------------- cache

_CACHE_LOCK = threading.Lock()
_CACHE: dict[str, Any] = {"signature": None, "payload": None}


def _signature(homes: list[Path]) -> tuple[Any, ...]:
    """Cheap on-disk signature: installed plugin folders + their manifest/JS files."""
    parts: list[Any] = []
    for home in homes:
        for rel in ("plugins", "desktop-plugins", "hermes-agent/apps/desktop/src/plugins"):
            root = home / rel
            if not root.is_dir():
                parts.append((str(root), 0))
                continue
            candidates = [root, *sorted(root.glob("*")), *sorted(root.glob("*/*"))]
            for path in candidates:
                try:
                    stat = path.stat()
                except OSError:
                    continue
                parts.append((str(path), stat.st_mtime_ns))
                for sub in ("dashboard/manifest.json", "desktop/plugin.js", "plugin.js", "plugin.yaml", "plugin.json"):
                    file_path = path / sub
                    try:
                        file_stat = file_path.stat()
                    except OSError:
                        continue
                    parts.append((str(file_path), file_stat.st_mtime_ns, file_stat.st_size))
    return tuple(parts)


def _cached_catalog(homes: Iterable[Path] | None = None, force: bool = False) -> dict[str, Any]:
    roots = [Path(h) for h in homes] if homes is not None else default_homes()
    signature = _signature(roots)
    if not force:
        with _CACHE_LOCK:
            if _CACHE["payload"] is not None and _CACHE["signature"] == signature:
                return copy.deepcopy(_CACHE["payload"])
    payload = build_catalog(roots)
    with _CACHE_LOCK:
        _CACHE["signature"] = signature
        _CACHE["payload"] = copy.deepcopy(payload)
    return payload


# ---------------------------------------------------------------------- routes


@router.get("/items")
def list_items() -> dict[str, Any]:
    """Every built-in Hermes view + every installed plugin page, grouped."""
    return _cached_catalog()


@router.post("/refresh")
def refresh_items() -> dict[str, Any]:
    """Drop the cached catalog and rescan installed plugins now."""
    payload = _cached_catalog(force=True)
    payload["refreshed"] = True
    return payload
