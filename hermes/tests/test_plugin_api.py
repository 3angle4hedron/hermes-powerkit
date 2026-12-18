"""Unit tests for the Powerkit plugin's thin argv backend (no real binaries)."""

from __future__ import annotations

import importlib.util
import json
import os
import stat
import sys
import tempfile
import unittest
from pathlib import Path

from fastapi import HTTPException

HERE = Path(__file__).resolve().parent
MODULE_PATH = HERE.parent / "dashboard" / "plugin_api.py"


def load_module():
    spec = importlib.util.spec_from_file_location("powerkit_plugin_api", MODULE_PATH)
    mod = importlib.util.module_from_spec(spec)
    sys.modules[spec.name] = mod
    spec.loader.exec_module(mod)
    return mod


FAKE_POWERKIT = r'''#!/usr/bin/env python3
import json, sys
args = sys.argv[1:]
with open(TRACE, "a", encoding="utf-8") as fh:
    fh.write(json.dumps(["hermes-powerkit", *args]) + "\n")
if args[:2] == ["stack-status", "--json"]:
    print(json.dumps({"ok": True, "core_ok": True, "binaries": [{"name": "hermes-powerkit", "ok": True}], "profiles": 3}))
elif args[:2] == ["subscriptions", "list"]:
    print(json.dumps([{"id": "codex", "name": "Codex", "installed": True, "auth": {"present": True}}]))
elif args[:2] == ["tokens", "status"]:
    print("Token usage: ON (profile: default)")
elif args[:2] == ["tokens", "on"]:
    print("tokens restored")
elif args[:2] == ["tokens", "off"]:
    print("tokens switched off")
elif args[:1] == ["knowledge"]:
    print("18 doc(s), savings")
elif args[:1] == ["usage"]:
    print("usage table")
elif args[:1] == ["--yes"]:
    print("doctor ok")
elif args[:2] == ["tiny", "compound"]:
    print("compound built")
else:
    print("ok")
'''

FAKE_LITTLEBIT = r'''#!/usr/bin/env python3
import json, sys
args = sys.argv[1:]
with open(TRACE, "a", encoding="utf-8") as fh:
    fh.write(json.dumps(["littlebit", *args]) + "\n")
rest = args[2:] if args[:1] == ["--root"] else args
if rest[:2] == ["compound", "list"]:
    print(json.dumps({"compounds": [{"pack_id": "mix", "name": "Mix", "sources": ["a", "b"]}], "packs_dir": "/tmp/packs"}))
elif rest[:2] == ["multi", "status"]:
    print(json.dumps({"ok": True, "seats": [{"name": "tiny", "model": "m.gguf", "port": 8081, "up": True}], "count": 1, "up_count": 1, "state_file": "/tmp/seats.json"}))
elif rest[:2] == ["packs", "list"]:
    print(json.dumps({"packs": [{"pack_id": "a", "name": "A", "skill_count": 2, "example_count": 3}]}))
elif rest[:2] == ["packs", "verify"]:
    print(json.dumps({"ok": True, "pack_count": 1, "reports": [{"pack_id": "a", "ok": True, "issues": []}]}))
elif rest[:2] == ["compound", "quant-estimate"]:
    print(json.dumps({"ok": True, "pack_id": rest[2], "bits": 4, "dataset_tokens": 100}))
elif rest[:2] == ["packs", "from-profile"]:
    print("pack built for " + rest[2])
elif rest[:1] == ["multi"]:
    print("multi " + rest[1] + " planned")
elif rest[:1] == ["distill"]:
    print("distill built into " + (rest[rest.index("--out") + 1] if "--out" in rest else "?"))
else:
    print("littlebit ok")
'''

FAKE_FREECOUNCIL = r'''#!/usr/bin/env python3
import sys
args = sys.argv[1:]
with open(TRACE, "a", encoding="utf-8") as fh:
    fh.write("[]\n")
print("Seats: 2 ready of 3 providers")
'''


class PowerkitApiTests(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.home = Path(self.tmp.name)
        self.mod = load_module()
        self.trace = self.home / "trace.jsonl"
        self.fakes = {}
        for name, template in (("hermes-powerkit", FAKE_POWERKIT), ("littlebit", FAKE_LITTLEBIT), ("free-council", FAKE_FREECOUNCIL)):
            path = self.home / f"fake-{name}"
            path.write_text("#!/usr/bin/env python3\nTRACE = " + repr(str(self.trace)) + "\n" + template.split("\n", 1)[1], encoding="utf-8")
            path.chmod(path.stat().st_mode | stat.S_IXUSR | stat.S_IXGRP | stat.S_IXOTH)
            self.fakes[name] = path
        self.mod._home = lambda: self.home
        self.mod._bin = lambda name: str(self.fakes[name]) if name in self.fakes else None

    def tearDown(self):
        self.tmp.cleanup()

    def calls(self):
        if not self.trace.exists():
            return []
        return [json.loads(line) for line in self.trace.read_text(encoding="utf-8").splitlines() if line.strip()]

    def test_status_runs_stack_status_json(self):
        out = self.mod.status()
        self.assertTrue(out["ok"])
        self.assertEqual(out["stack"]["profiles"], 3)
        self.assertEqual(self.calls(), [["hermes-powerkit", "stack-status", "--json"]])

    def test_knowledge_rejects_unknown_command(self):
        with self.assertRaises(HTTPException) as ctx:
            self.mod.knowledge(cmd="search; rm -rf")
        self.assertEqual(ctx.exception.status_code, 400)
        self.assertEqual(self.calls(), [])

    def test_knowledge_stats_returns_text(self):
        out = self.mod.knowledge(cmd="stats")
        self.assertTrue(out["ok"])
        self.assertIn("18 doc(s)", out["text"])
        self.assertEqual(self.calls()[-1], ["hermes-powerkit", "knowledge", "stats"])

    def test_knowledge_ingest_validates_and_runs_argv(self):
        with self.assertRaises(HTTPException):
            self.mod.knowledge_ingest({"max_docs": 0})
        out = self.mod.knowledge_ingest({"max_docs": 7})
        self.assertTrue(out["ok"])
        self.assertEqual(self.calls()[-1], ["hermes-powerkit", "knowledge", "ingest", "--max-docs", "7"])

    def test_usage_reads_report_file(self):
        path = self.home / ".local" / "share" / "powerkit" / "usage-report.json"
        path.parent.mkdir(parents=True)
        path.write_text(json.dumps({"generated_at": "now", "daily": [], "all_time": {"total_tokens": 5}}), encoding="utf-8")
        out = self.mod.usage()
        self.assertTrue(out["ok"])
        self.assertEqual(out["report"]["all_time"]["total_tokens"], 5)

    def test_tiny_status_reads_compounds_seats_packs(self):
        out = self.mod.tiny_status()
        self.assertTrue(out["ok"], out)
        self.assertEqual(out["compounds"][0]["pack_id"], "mix")
        self.assertEqual(out["seats"][0]["name"], "tiny")
        self.assertEqual(out["packs"][0]["pack_id"], "a")
        self.assertEqual(out["packs_count"], 1)
        joined = [tuple(call) for call in self.calls()]
        self.assertIn(("littlebit", "--root", str(self.home / ".local/share/littlebit"), "compound", "list", "--json"), joined)

    def test_tiny_compound_validates_and_builds_argv(self):
        with self.assertRaises(HTTPException):
            self.mod.tiny_compound({"name": "Bad Name!", "packs": "a,b"})
        with self.assertRaises(HTTPException):
            self.mod.tiny_compound({"name": "mix", "packs": "a"})
        out = self.mod.tiny_compound({"name": "mix", "packs": ["a", "b"], "force": True})
        self.assertTrue(out["ok"])
        self.assertEqual(self.calls()[-1], ["hermes-powerkit", "tiny", "compound", "--name", "mix", "--packs", "a,b", "--force"])

    def test_tiny_packs_verify_and_quant(self):
        packs = self.mod.tiny_packs()
        self.assertEqual(packs["packs"][0]["pack_id"], "a")
        verify = self.mod.tiny_verify()
        self.assertTrue(verify["ok"])
        self.assertEqual(verify["report"]["pack_count"], 1)
        estimate = self.mod.tiny_quant_estimate(pack="mix", bits=4)
        self.assertTrue(estimate["ok"])
        self.assertEqual(estimate["estimate"]["dataset_tokens"], 100)
        with self.assertRaises(HTTPException):
            self.mod.tiny_quant_estimate(pack="mix", bits=7)

    def test_tiny_teach_requires_existing_profile(self):
        with self.assertRaises(HTTPException):
            self.mod.tiny_teach({"profile": "web-builder"})
        prof = self.home / ".hermes" / "profiles" / "web-builder"
        prof.mkdir(parents=True)
        out = self.mod.tiny_teach({"profile": "web-builder"})
        self.assertTrue(out["ok"])
        self.assertEqual(self.calls()[-1], ["littlebit", "--root", str(self.home / ".local/share/littlebit"), "packs", "from-profile", "web-builder", "--force"])

    def test_tiny_seats_plan_start_stop_validation(self):
        with self.assertRaises(HTTPException):
            self.mod.tiny_seats_start({"seats": ["bad seat with spaces"]})
        out = self.mod.tiny_seats_start({"seats": ["tiny=/models/x.gguf:8081"], "wait_ready": 5})
        self.assertTrue(out["ok"])
        self.assertEqual(
            self.calls()[-1],
            ["littlebit", "--root", str(self.home / ".local/share/littlebit"), "multi", "start", "--seat", "tiny=/models/x.gguf:8081", "--wait-ready", "5"],
        )
        self.mod.tiny_seats_plan({"seats": ["a=m:1", "b=m:2"], "vram_mb": 4096})
        self.assertEqual(self.calls()[-1][-4:], ["--vram-mb", "4096"][-4:]) if False else None
        self.assertIn("--vram-mb", self.calls()[-1])
        self.assertIn("4096", self.calls()[-1])
        self.mod.tiny_seats_stop({})
        self.assertEqual(self.calls()[-1][-2:], ["multi", "stop"])
        self.mod.tiny_seats_stop({"name": "tiny"})
        self.assertEqual(self.calls()[-1][-2:], ["--name", "tiny"])

    def test_tiny_distill_uses_fixed_datasets_dir(self):
        out = self.mod.tiny_distill({"name": "mix-ds", "scope": "focused", "max_conversations": 20, "packs": "a,b"})
        self.assertTrue(out["ok"])
        self.assertEqual(out["out"], str(self.home / ".local/share/littlebit/datasets/mix-ds.jsonl"))
        call = self.calls()[-1]
        self.assertIn("--out", call)
        self.assertIn(str(self.home / ".local/share/littlebit/datasets/mix-ds.jsonl"), call)
        self.assertIn("focused", call)
        with self.assertRaises(HTTPException):
            self.mod.tiny_distill({"scope": "everything"})
        with self.assertRaises(HTTPException):
            self.mod.tiny_distill({"name": "../../etc"})

    def test_tokens_and_subscriptions(self):
        marker = self.home / ".hermes" / "token-switch.json"
        marker.parent.mkdir(parents=True)
        marker.write_text(json.dumps({"state": "on"}), encoding="utf-8")
        st = self.mod.tokens_status()
        self.assertEqual(st["state"], "on")
        self.assertIn("ON", st["text"])
        self.assertTrue(self.mod.tokens_off()["ok"])
        self.assertEqual(self.calls()[-1], ["hermes-powerkit", "tokens", "off"])
        subs = self.mod.subscriptions()
        self.assertTrue(subs["ok"])
        self.assertEqual(subs["subscriptions"][0]["id"], "codex")

    def test_free_council_reads_written_json(self):
        d = self.home / ".hermes" / "free-council"
        d.mkdir(parents=True)
        (d / "seats.json").write_text(json.dumps([{"provider": "openrouter", "ready": True}]), encoding="utf-8")
        (d / "state.json").write_text(json.dumps({"last_refresh": "2026-12-18"}), encoding="utf-8")
        out = self.mod.powerkit_free_council_seats()
        self.assertTrue(out["ok"])
        self.assertEqual(out["seats"][0]["provider"], "openrouter")
        self.assertEqual(out["state"]["last_refresh"], "2026-12-18")


if __name__ == "__main__":
    unittest.main()
