"""Unit tests for the Sidebar plugin API (dashboard/plugin_api.py).

Run from this directory:
    python3 -m unittest -v test_plugin_api
"""

from __future__ import annotations

import json
import os
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

import plugin_api  # noqa: E402

PAGE_JS = """
export default {{
  id: {name!r},
  register(ctx) {{
    ctx.register({{ id: 'page', area: ROUTES_AREA, data: {{ path: {path!r} }}, render: () => null }})
    {extra}
  }}
}}
"""

NAV_REG = "ctx.register({{ id: 'nav', area: SIDEBAR_NAV_AREA, data: {{ path: {!r}, label: 'X', codicon: 'plug' }} }})"


def write(path: Path, text: str) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(text, encoding="utf-8")


class SidebarCatalogTests(unittest.TestCase):
    def setUp(self) -> None:
        self._tmp = tempfile.TemporaryDirectory()
        self.home = Path(self._tmp.name)

    def tearDown(self) -> None:
        self._tmp.cleanup()

    def add_plugin(self, rel: str, path: str, *, nav: bool = False, manifest: dict | None = None) -> Path:
        pkg = self.home / "plugins" / rel
        extra = NAV_REG.format(path) if nav else ""
        write(pkg / "desktop" / "plugin.js", PAGE_JS.format(name=pkg.name, path=path, extra=extra))
        write(pkg / "plugin.yaml", f"name: {pkg.name}\nversion: 1.0.0\n")
        if manifest is not None:
            write(pkg / "dashboard" / "manifest.json", json.dumps(manifest))
        return pkg

    def add_desktop_plugin(self, name: str, path: str, *, nav: bool = False) -> Path:
        pkg = self.home / "desktop-plugins" / name
        extra = NAV_REG.format(path) if nav else ""
        write(pkg / "plugin.js", PAGE_JS.format(name=name, path=path, extra=extra))
        return pkg

    # ------------------------------------------------------------ built-ins

    def test_builtin_catalog_has_every_desktop_view(self) -> None:
        catalog = plugin_api.build_catalog(homes=[self.home])
        paths = {item["path"] for item in catalog["items"]}
        self.assertEqual(
            paths,
            {
                "/", "/agents", "/artifacts", "/capabilities", "/command-center", "/connections", "/cron",
                "/design-system", "/inbox", "/messaging", "/profiles", "/session-import", "/settings",
                "/starmap", "/webhooks",
            },
        )
        self.assertEqual([g["id"] for g in catalog["groups"]], ["workspace", "tools", "system"])
        self.assertEqual([g["label"] for g in catalog["groups"]], ["Workspace", "Tools", "System"])
        self.assertEqual(catalog["counts"]["total"], 15)
        self.assertEqual(len({item["path"] for item in catalog["items"]}), 15)

    def test_group_bands_and_ascending_order(self) -> None:
        catalog = plugin_api.build_catalog(homes=[self.home])
        ranks = {"workspace": 0, "tools": 1, "system": 2}
        orders = [item["order"] for item in catalog["items"]]
        self.assertEqual(orders, sorted(orders))
        for item in catalog["items"]:
            self.assertEqual(item["order"] // 1000, ranks[item["group"]])
        flat_groups = [(item["group"], item["order"]) for item in catalog["items"]]
        self.assertEqual(flat_groups, sorted(flat_groups, key=lambda pair: pair[1]))

    def test_core_sidebar_rows_marked_native(self) -> None:
        catalog = plugin_api.build_catalog(homes=[self.home])
        by_path = {item["path"]: item for item in catalog["items"]}
        for path in ("/capabilities", "/messaging", "/inbox", "/artifacts", "/cron"):
            self.assertTrue(by_path[path]["native_nav"], path)
        for path in ("/", "/agents", "/connections", "/command-center", "/webhooks", "/starmap",
                     "/session-import", "/profiles", "/settings", "/design-system"):
            self.assertFalse(by_path[path]["native_nav"], path)
        # 15 built-ins - 5 already in the core sidebar = 10 rows this plugin adds.
        self.assertEqual(catalog["counts"]["native_nav"], 5)
        self.assertEqual(catalog["counts"]["added"], 10)

    # ----------------------------------------------------------- discovery

    def test_discovers_unified_nested_desktop_and_bundled_plugins(self) -> None:
        self.add_plugin(
            "demo",
            "/demo",
            manifest={
                "name": "demo",
                "label": "Demo App",
                "tab": {"path": "/demo"},
                "sidebar": {"group": "workspace", "label": "Demo Lab", "codicon": "zap"},
            },
        )
        self.add_plugin("category/nested", "/nested")
        self.add_desktop_plugin("standalone", "/standalone")
        write(
            self.home / "hermes-agent" / "apps" / "desktop" / "src" / "plugins" / "kanban" / "plugin.tsx",
            "const x = { area: ROUTES_AREA, data: { path: '/kanban' } }\n",
        )

        catalog = plugin_api.build_catalog(homes=[self.home])
        by_path = {item["path"]: item for item in catalog["items"]}

        demo = by_path["/demo"]
        self.assertEqual(demo["label"], "Demo Lab")
        self.assertEqual(demo["group"], "workspace")
        self.assertEqual(demo["codicon"], "zap")
        self.assertEqual(demo["origin"], "unified")
        self.assertEqual(demo["source"], "plugins/demo/desktop/plugin.js")
        self.assertFalse(demo["native_nav"])

        nested = by_path["/nested"]
        self.assertEqual(nested["plugin"], "nested")
        self.assertEqual(nested["origin"], "unified")
        self.assertEqual(nested["label"], "Nested")

        standalone = by_path["/standalone"]
        self.assertEqual(standalone["plugin"], "standalone")
        self.assertEqual(standalone["origin"], "desktop")

        self.assertEqual(by_path["/kanban"]["plugin"], "kanban")
        self.assertEqual(by_path["/kanban"]["origin"], "bundled")
        self.assertEqual(by_path["/kanban"]["label"], "Kanban")

        groups = {g["id"]: [i["path"] for i in g["items"]] for g in catalog["groups"]}
        self.assertIn("/demo", groups["workspace"])
        self.assertIn("/nested", groups["tools"])
        self.assertIn("/standalone", groups["tools"])
        self.assertIn("/kanban", groups["tools"])

    def test_plugin_with_own_sidebar_nav_is_native(self) -> None:
        self.add_plugin("selfnav", "/selfnav", nav=True)
        self.add_desktop_plugin("selfnav2", "/selfnav2", nav=True)

        catalog = plugin_api.build_catalog(homes=[self.home])
        by_path = {item["path"]: item for item in catalog["items"]}
        self.assertTrue(by_path["/selfnav"]["native_nav"])
        self.assertTrue(by_path["/selfnav2"]["native_nav"])
        added_paths = {item["path"] for item in catalog["items"] if not item["native_nav"]}
        self.assertNotIn("/selfnav", added_paths)
        self.assertNotIn("/selfnav2", added_paths)

    def test_dedupes_by_path_and_never_shadows_a_builtin(self) -> None:
        self.add_plugin("one", "/dup")
        self.add_desktop_plugin("two", "/dup")
        self.add_plugin("thief", "/settings")

        catalog = plugin_api.build_catalog(homes=[self.home])
        dup_items = [item for item in catalog["items"] if item["path"] == "/dup"]
        self.assertEqual(len(dup_items), 1)
        self.assertEqual(dup_items[0]["plugin"], "one")  # unified root scanned before desktop root
        settings_items = [item for item in catalog["items"] if item["path"] == "/settings"]
        self.assertEqual(len(settings_items), 1)
        self.assertEqual(settings_items[0]["kind"], "builtin")

    def test_skips_itself_hidden_plugins_and_secondary_routes_get_distinct_labels(self) -> None:
        self.add_plugin("sidebar", "/sidebar-self")
        pkg = self.home / "plugins" / "multi"
        write(
            pkg / "desktop" / "plugin.js",
            "const a = { area: ROUTES_AREA, data: { path: '/multi-a' } }\n"
            "const b = { area: ROUTES_AREA, data: { path: '/multi-b' } }\n",
        )
        write(pkg / "dashboard" / "manifest.json", json.dumps({"name": "multi", "label": "Multi", "tab": {"path": "/multi-a"}}))
        self.add_plugin("sneaky", "/sneaky", manifest={"name": "sneaky", "sidebar": {"hidden": True}})

        catalog = plugin_api.build_catalog(homes=[self.home])
        by_path = {item["path"]: item for item in catalog["items"]}
        self.assertNotIn("/sidebar-self", by_path)
        self.assertNotIn("/sneaky", by_path)
        self.assertEqual(by_path["/multi-a"]["label"], "Multi")
        self.assertEqual(by_path["/multi-b"]["label"], "Multi · Multi B")

    # -------------------------------------------------------------- HTTP

    def test_http_endpoint_returns_catalog(self) -> None:
        try:
            from fastapi import FastAPI
            from fastapi.testclient import TestClient
        except ImportError as exc:  # pragma: no cover - environment guard
            self.skipTest(f"fastapi test deps missing: {exc}")

        self.add_plugin("demo", "/demo")
        app = FastAPI()
        app.include_router(plugin_api.router, prefix="/api/plugins/sidebar")
        original = plugin_api.default_homes
        plugin_api.default_homes = lambda: [self.home]  # type: ignore[assignment]
        try:
            client = TestClient(app)
            response = client.get("/api/plugins/sidebar/items")
        finally:
            plugin_api.default_homes = original

        self.assertEqual(response.status_code, 200)
        payload = response.json()
        self.assertEqual(payload["plugin"], "sidebar")
        self.assertEqual([g["id"] for g in payload["groups"]], ["workspace", "tools", "system"])
        self.assertEqual(payload["counts"]["total"], len(payload["items"]))
        self.assertIn("/demo", {item["path"] for item in payload["items"]})
        self.assertEqual(sum(len(g["items"]) for g in payload["groups"]), len(payload["items"]))

    # -------------------------------------------------- parity with routes.ts

    def test_builtin_list_matches_desktop_routes_table(self) -> None:
        candidates = [
            os.environ.get("HERMES_AGENT_CHECKOUT", ""),
            str(Path.home() / ".hermes" / "hermes-agent"),
        ]
        routes_ts = next(
            (Path(c) / "apps" / "desktop" / "src" / "app" / "routes.ts" for c in candidates if c and (Path(c) / "apps" / "desktop" / "src" / "app" / "routes.ts").is_file()),
            None,
        )
        if routes_ts is None:
            self.skipTest("hermes-agent desktop checkout not found")

        import re

        text = routes_ts.read_text(encoding="utf-8")
        constants = dict(re.findall(r"export const (\w+_ROUTE)\s*=\s*'([^']+)'", text))
        constants.setdefault("NEW_CHAT_ROUTE", "/")  # defined in lib/route-owner.ts
        table = re.search(r"export const APP_ROUTES = \[(.*?)\] as const", text, re.S)
        assert table is not None
        app_paths = set()
        for route_id, const_name in re.findall(r"id:\s*'([^']+)'\s*,\s*path:\s*(\w+)", table.group(1)):
            app_paths.add(constants[const_name])
        builtin_paths = {item["path"] for item in plugin_api.BUILTIN_VIEWS}
        self.assertEqual(builtin_paths, app_paths)


class ManifestSidebarContractTests(unittest.TestCase):
    """sidebar manifest: group / icon / panel / label / category / badge."""

    def setUp(self) -> None:
        self._tmp = tempfile.TemporaryDirectory()
        self.home = Path(self._tmp.name)

    def tearDown(self) -> None:
        self._tmp.cleanup()

    def add_plugin(self, name: str, path: str, manifest: dict) -> None:
        pkg = self.home / "plugins" / name
        write(pkg / "desktop" / "plugin.js", PAGE_JS.format(name=name, path=path, extra=""))
        write(pkg / "plugin.yaml", f"name: {name}\nversion: 1.0.0\n")
        write(pkg / "dashboard" / "manifest.json", json.dumps(manifest))

    def test_manifest_contract_fields_reach_the_item(self) -> None:
        self.add_plugin(
            "buildlab",
            "/buildlab",
            {
                "name": "buildlab",
                "label": "Build Lab",
                "tab": {"path": "/buildlab"},
                "sidebar": {
                    "group": "tools",
                    "category": "Builds",
                    "icon": "zap",
                    "panel": "right",
                    "label": "Build Lab",
                    "badge": 3,
                    "order": 5,
                },
            },
        )
        catalog = plugin_api.build_catalog(homes=[self.home])
        item = next(i for i in catalog["items"] if i["path"] == "/buildlab")
        self.assertEqual(item["group"], "tools")
        self.assertEqual(item["category"], "builds")
        self.assertEqual(item["codicon"], "zap")
        self.assertEqual(item["panel"], "right")
        self.assertEqual(item["label"], "Build Lab")
        self.assertEqual(item["badge"], 3)
        self.assertEqual(item["plugin_order"], 5)

    def test_defaults_are_main_panel_and_group_category(self) -> None:
        self.add_plugin(
            "plainpage",
            "/plainpage",
            {"name": "plainpage", "tab": {"path": "/plainpage"}, "sidebar": {"group": "workspace"}},
        )
        catalog = plugin_api.build_catalog(homes=[self.home])
        item = next(i for i in catalog["items"] if i["path"] == "/plainpage")
        self.assertEqual(item["panel"], "main")
        self.assertEqual(item["category"], "workspace")
        self.assertNotIn("badge", item)

    def test_invalid_panel_falls_back_to_main(self) -> None:
        self.add_plugin(
            "oddpanel",
            "/oddpanel",
            {"name": "oddpanel", "tab": {"path": "/oddpanel"}, "sidebar": {"panel": "left"}},
        )
        catalog = plugin_api.build_catalog(homes=[self.home])
        item = next(i for i in catalog["items"] if i["path"] == "/oddpanel")
        self.assertEqual(item["panel"], "main")


class AutoSidebarDiscoveryTests(unittest.TestCase):
    """Every installed plugin page is added automatically — no hand listing."""

    def setUp(self) -> None:
        self._tmp = tempfile.TemporaryDirectory()
        self.home = Path(self._tmp.name)
        self._catalog_cache = plugin_api._CACHE
        plugin_api._CACHE = {"signature": None, "payload": None}

    def tearDown(self) -> None:
        plugin_api._CACHE = self._catalog_cache
        self._tmp.cleanup()

    def add_unified(self, name: str, *, yaml_label: str = "", manifest: dict | None = None,
                    manifest_only: bool = False, js: str | None = None) -> Path:
        pkg = self.home / "plugins" / name
        write(pkg / "plugin.yaml", f"name: {name}\n" + (f"label: {yaml_label}\n" if yaml_label else ""))
        if manifest is not None:
            write(pkg / "dashboard" / "manifest.json", json.dumps(manifest))
        if not manifest_only:
            write(pkg / "desktop" / "plugin.js", js or PAGE_JS.format(name=name, path=f"/{name}", extra=""))
        return pkg

    def test_manifest_only_plugin_gets_an_item_with_its_tab_route(self) -> None:
        self.add_unified(
            "host-exec",
            manifest_only=True,
            manifest={"name": "host-exec", "label": "Host Exec", "tab": {"path": "/host-exec", "hidden": True}},
        )
        catalog = plugin_api.build_catalog(homes=[self.home])
        by_path = {item["path"]: item for item in catalog["items"]}

        self.assertIn("/host-exec", by_path)
        item = by_path["/host-exec"]
        self.assertEqual(item["label"], "Host Exec")
        self.assertEqual(item["plugin"], "host-exec")
        self.assertEqual(item["declared_by"], "manifest")
        self.assertEqual(item["source"], "plugins/host-exec/dashboard/manifest.json")
        # Built-ins stay in the catalog next to the plugin pages.
        self.assertIn("/settings", by_path)
        self.assertEqual(by_path["/settings"]["kind"], "builtin")
        self.assertEqual(catalog["counts"]["total"], 16)

    def test_manifest_without_a_route_falls_back_to_plugin_name(self) -> None:
        self.add_unified(
            "godot-studio",
            yaml_label="Godot Studio",
            manifest_only=True,
            manifest={"name": "godot-studio", "api": "plugin_api.py"},
        )
        catalog = plugin_api.build_catalog(homes=[self.home])
        item = next(i for i in catalog["items"] if i["plugin"] == "godot-studio")
        self.assertEqual(item["path"], "/godot-studio")
        self.assertEqual(item["label"], "Godot Studio")
        self.assertEqual(item["declared_by"], "manifest")

    def test_manifest_nav_object_and_sidebar_path_are_routes(self) -> None:
        self.add_unified(
            "navvy",
            manifest_only=True,
            manifest={"name": "navvy", "nav": {"path": "/navvy-page"}, "label": "Navvy"},
        )
        self.add_unified(
            "sidey",
            manifest_only=True,
            manifest={"name": "sidey", "sidebar": {"path": "/sidey-page", "label": "Sidey", "group": "workspace"}},
        )
        catalog = plugin_api.build_catalog(homes=[self.home])
        by_path = {item["path"]: item for item in catalog["items"]}
        self.assertIn("/navvy-page", by_path)
        self.assertEqual(by_path["/sidey-page"]["group"], "workspace")
        self.assertEqual(by_path["/sidey-page"]["label"], "Sidey")

    def test_const_path_alias_in_desktop_plugin_is_resolved(self) -> None:
        js = (
            "const PATH = '/design'\n"
            "export default {\n"
            "  register(ctx) {\n"
            "    ctx.registerMany([\n"
            "      { id: 'page', area: ROUTES_AREA, title: 'Design', data: { path: PATH }, render: () => null },\n"
            "      { id: 'nav', area: SIDEBAR_NAV_AREA, data: { path: PATH, label: 'Design', codicon: 'paintcan' } }\n"
            "    ])\n"
            "  }\n"
            "}\n"
        )
        self.add_unified("design-review", manifest={"name": "design-review", "label": "Design"}, js=js)
        catalog = plugin_api.build_catalog(homes=[self.home])
        by_path = {item["path"]: item for item in catalog["items"]}
        self.assertIn("/design", by_path)
        item = by_path["/design"]
        self.assertEqual(item["declared_by"], "desktop")
        self.assertTrue(item["native_nav"])  # the plugin ships its own sidebar.nav row

    def test_plugin_with_no_manifest_and_no_routes_is_not_a_screen(self) -> None:
        # Desktop half with only a pane/status-bar contribution: not a page.
        write(
            self.home / "plugins" / "rtk" / "plugin.yaml",
            "name: rtk\n",
        )
        write(
            self.home / "plugins" / "rtk" / "desktop" / "plugin.js",
            "export default { id: 'rtk', register(ctx) { ctx.register({ id: 'pane', area: 'panes' }) } }\n",
        )
        catalog = plugin_api.build_catalog(homes=[self.home])
        self.assertEqual(catalog["counts"]["total"], 15)

    def test_installed_plugin_directory_with_manifest_is_detected_after_install(self) -> None:
        self.add_unified("one", manifest={"name": "one", "tab": {"path": "/one"}})
        catalog = plugin_api.build_catalog(homes=[self.home])
        self.assertIn("/one", {i["path"] for i in catalog["items"]})
        self.assertEqual(catalog["counts"]["total"], 16)

    def test_post_refresh_rescans_and_finds_a_new_plugin(self) -> None:
        try:
            from fastapi import FastAPI
            from fastapi.testclient import TestClient
        except ImportError as exc:  # pragma: no cover - environment guard
            self.skipTest(f"fastapi test deps missing: {exc}")

        app = FastAPI()
        app.include_router(plugin_api.router, prefix="/api/plugins/sidebar")
        original = plugin_api.default_homes
        plugin_api.default_homes = lambda: [self.home]  # type: ignore[assignment]
        try:
            client = TestClient(app)
            first = client.get("/api/plugins/sidebar/items")
            self.assertEqual(first.status_code, 200)
            self.assertNotIn("/fresh", {i["path"] for i in first.json()["items"]})

            self.add_unified("fresh", manifest_only=True, manifest={"name": "fresh", "label": "Fresh", "tab": {"path": "/fresh"}})

            refreshed = client.post("/api/plugins/sidebar/refresh")
            self.assertEqual(refreshed.status_code, 200)
            payload = refreshed.json()
            self.assertTrue(payload["refreshed"])
            paths = {item["path"] for item in payload["items"]}
            self.assertIn("/fresh", paths)
            self.assertIn("/settings", paths)  # built-ins still present after the rescan
            self.assertEqual(payload["counts"]["total"], len(payload["items"]))

            # The cached GET now serves the refreshed catalog too.
            after = client.get("/api/plugins/sidebar/items").json()
            self.assertIn("/fresh", {i["path"] for i in after["items"]})
        finally:
            plugin_api.default_homes = original


if __name__ == "__main__":
    unittest.main(verbosity=2)
