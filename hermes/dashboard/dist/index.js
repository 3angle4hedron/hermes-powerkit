/**
 * Hermes Powerkit — in-app dashboard plugin UI.
 * Plain IIFE: presentation only. Every action calls /api/plugins/powerkit/*
 * (same origin, session auth handled by SDK.fetchJSON) and the backend runs
 * fixed Rust binary subcommands. No iframe, no external URL.
 */
(function () {
  "use strict";
  const SDK = window.__HERMES_PLUGIN_SDK__;
  if (!SDK || !window.__HERMES_PLUGINS__) return;
  const React = SDK.React;
  const h = React.createElement;
  const hooks = SDK.hooks || {};
  const useState = hooks.useState || React.useState;
  const useEffect = hooks.useEffect || React.useEffect;
  const C = SDK.components || {};

  const Card = C.Card || "div";
  const CardHeader = C.CardHeader || "div";
  const CardTitle = C.CardTitle || "div";
  const CardContent = C.CardContent || "div";
  const Badge = C.Badge || "span";
  const Button = C.Button || function FallbackButton(props) {
    const p = Object.assign({ type: "button" }, props);
    return h("button", Object.assign({}, p, {
      style: Object.assign({ minHeight: 44, padding: "8px 16px", borderRadius: 8, border: "1px solid var(--color-border, #444)", background: "transparent", color: "inherit", cursor: "pointer" }, props.style || {}),
    }));
  };
  const Input = C.Input || function FallbackInput(props) {
    return h("input", Object.assign({}, props, {
      style: Object.assign({ width: "100%", minHeight: 44, padding: "8px 12px", borderRadius: 8, border: "1px solid var(--color-border, #444)", background: "transparent", color: "inherit" }, props.style || {}),
    }));
  };
  const Label = C.Label || "label";
  const Checkbox = C.Checkbox || function FallbackCheckbox(props) {
    const p = Object.assign({}, props);
    delete p.onCheckedChange;
    return h("input", Object.assign({}, p, {
      type: "checkbox",
      checked: !!props.checked,
      onChange: function (e) { if (props.onCheckedChange) props.onCheckedChange(e.target.checked); },
      style: { width: 22, height: 22 },
    }));
  };

  function Select(props) {
    // SDK Select is a shadcn-style popup with onValueChange; fall back to native <select>.
    if (C.Select && C.SelectOption) {
      const kids = (props.options || []).map(function (o) {
        return h(C.SelectOption, { key: o.value, value: o.value }, o.label);
      });
      return h(C.Select, {
        value: props.value,
        className: props.className || "min-h-[44px]",
        disabled: props.disabled,
        onValueChange: function (v) { props.onChange(v == null ? "" : String(v)); },
      }, kids);
    }
    return h("select", {
      value: props.value,
      disabled: props.disabled,
      onChange: function (e) { props.onChange(e.target.value); },
      style: { width: "100%", minHeight: 44, padding: "8px 12px", borderRadius: 8, border: "1px solid var(--color-border, #444)", background: "transparent", color: "inherit" },
      children: (props.options || []).map(function (o) {
        return h("option", { key: o.value, value: o.value }, o.label);
      }),
    });
  }

  function fetchJSON(path, opts) {
    opts = opts || {};
    const init = { method: opts.method || "GET" };
    if (opts.body !== undefined) {
      init.headers = { "Content-Type": "application/json" };
      init.body = JSON.stringify(opts.body);
    }
    if (typeof SDK.fetchJSON === "function") return SDK.fetchJSON(path, init);
    return fetch(path, Object.assign({ credentials: "same-origin" }, init)).then(function (r) {
      return r.text().then(function (t) {
        let data = null;
        try { data = t ? JSON.parse(t) : null; } catch (e) { data = null; }
        if (!r.ok) {
          let msg = (data && (data.detail || data.error)) || t || ("HTTP " + r.status);
          if (typeof msg !== "string") msg = JSON.stringify(msg);
          throw new Error(msg);
        }
        return data || {};
      });
    });
  }

  function errText(err) {
    if (!err) return "";
    if (typeof err === "string") return err;
    return err.message || String(err);
  }

  function Panel(props) {
    return h(Card, { className: "rounded-xl border p-4 mb-3 " + (props.className || "") },
      h(CardHeader, { className: "pb-2" }, h(CardTitle, { className: "text-base font-semibold" }, props.title)),
      h(CardContent, { className: "flex flex-col gap-3" }, props.children)
    );
  }

  function Row(label, value) {
    return h("div", { className: "flex flex-wrap items-center justify-between gap-2 text-sm" },
      h("span", { className: "text-(--ui-text-tertiary, #888)" }, label),
      h("span", { className: "font-mono text-xs break-all" }, value == null ? "—" : String(value))
    );
  }

  function Pill(props) {
    return h(Badge, { className: "px-2 py-0.5 rounded-md text-xs " + (props.ok ? "bg-green-500/15" : "bg-red-500/15") }, props.children);
  }

  function Pre(props) {
    return h("pre", { style: { whiteSpace: "pre-wrap", wordBreak: "break-word", fontFamily: "ui-monospace, monospace", fontSize: 12, lineHeight: 1.45, maxHeight: 340, overflow: "auto", padding: 10, borderRadius: 8, border: "1px solid var(--color-border, #333)", background: "rgba(127,127,127,0.06)" } }, props.children);
  }

  function Msg(props) {
    if (!props.text) return null;
    return h("div", { className: "text-sm rounded-lg px-3 py-2 " + (props.ok ? "bg-green-500/10" : "bg-red-500/10") }, props.text);
  }

  // ---------------------------------------------------------------- Status
  function StatusTab() {
    const [data, setData] = useState(null);
    const [err, setErr] = useState("");
    const [loading, setLoading] = useState(false);
    const [doctorText, setDoctorText] = useState("");
    const [doctorBusy, setDoctorBusy] = useState(false);

    function load() {
      setLoading(true); setErr("");
      fetchJSON("/api/plugins/powerkit/status").then(function (d) { setData(d); }).catch(function (e) { setErr(errText(e)); }).finally(function () { setLoading(false); });
    }
    useEffect(function () {
      load();
      const t = setInterval(load, 30000);
      return function () { clearInterval(t); };
    }, []);

    function runDoctor() {
      setDoctorBusy(true); setDoctorText("");
      fetchJSON("/api/plugins/powerkit/doctor").then(function (d) { setDoctorText(d.text || d.error || ""); }).catch(function (e) { setDoctorText(errText(e)); }).finally(function () { setDoctorBusy(false); });
    }

    const stack = data && data.stack;
    return h("div", null,
      h("div", { className: "flex flex-wrap gap-2 items-center" },
        h(Button, { onClick: load, disabled: loading }, loading ? "Checking…" : "Refresh status"),
        h(Button, { onClick: runDoctor, disabled: doctorBusy }, doctorBusy ? "Running doctor…" : "Run doctor")
      ),
      err ? h(Msg, { text: err, ok: false }) : null,
      data && data.ok ? h(Panel, { title: "Stack health" },
        h(Row, { label: "Overall", value: stack && stack.ok ? "ok" : "attention needed" }),
        h(Row, { label: "Core binaries", value: stack && stack.core_ok ? "ok" : "missing required binary" }),
        h(Row, { label: "Profiles", value: stack && stack.profiles ? stack.profiles : "—" }),
        h(Row, { label: "LittleBit packs", value: stack ? (stack.packs_ok ? "verified" : "not ok") + " (" + (stack.packs_count || 0) + ")" : "—" }),
        stack && stack.packs_detail ? h("div", { className: "text-xs opacity-70" }, stack.packs_detail) : null
      ) : null,
      data && !data.ok ? h(Msg, { text: data.error || "status failed", ok: false }) : null,
      stack && Array.isArray(stack.binaries) ? h(Panel, { title: "Binaries" },
        stack.binaries.map(function (b) {
          return h("div", { key: b.name, className: "flex items-start justify-between gap-2 text-sm" },
            h("span", null, b.name, b.required ? "" : " (optional)"),
            h("span", { className: "text-xs font-mono break-all text-right" }, (b.ok ? "ok" : "missing") + " " + (b.detail || ""))
          );
        })
      ) : null,
      stack && Array.isArray(stack.services) ? h(Panel, { title: "Services" },
        stack.services.map(function (s) {
          return h("div", { key: s.name, className: "flex items-center justify-between gap-2 text-sm" },
            h("span", null, s.name),
            h(Pill, { ok: s.ok }, s.detail || (s.ok ? "ok" : "down"))
          );
        })
      ) : null,
      stack && Array.isArray(stack.hubs) ? h(Panel, { title: "Hubs" },
        stack.hubs.map(function (hub) {
          return h("div", { key: hub.name, className: "flex flex-col gap-1 text-sm" },
            h("div", { className: "flex items-center justify-between gap-2" },
              h("span", null, hub.name),
              h(Pill, { ok: hub.ok }, hub.ok ? "ok" : "down")
            ),
            h("div", { className: "text-xs font-mono opacity-60 break-all" }, hub.detail || "")
          );
        })
      ) : null,
      doctorText ? h(Panel, { title: "Doctor output" }, h(Pre, null, doctorText)) : null
    );
  }

  // ------------------------------------------------------------- Knowledge
  function KnowledgeTab() {
    const [cmd, setCmd] = useState("stats");
    const [res, setRes] = useState(null);
    const [err, setErr] = useState("");
    const [busy, setBusy] = useState(false);
    const [maxDocs, setMaxDocs] = useState("50");
    const [ingestRes, setIngestRes] = useState("");
    const [ingestBusy, setIngestBusy] = useState(false);

    function load(which) {
      const c = which || cmd;
      setBusy(true); setErr("");
      fetchJSON("/api/plugins/powerkit/knowledge?cmd=" + encodeURIComponent(c)).then(function (d) { setRes(d); }).catch(function (e) { setErr(errText(e)); }).finally(function () { setBusy(false); });
    }
    useEffect(function () { load("stats"); }, []);

    function ingest() {
      const n = parseInt(maxDocs, 10);
      if (!(n >= 1 && n <= 500)) { setErr("max docs must be 1–500"); return; }
      setIngestBusy(true); setIngestRes(""); setErr("");
      fetchJSON("/api/plugins/powerkit/knowledge/ingest", { method: "POST", body: { max_docs: n } }).then(function (d) {
        setIngestRes(d.text || (d.ok ? "ingest complete" : d.error || "failed"));
        load(cmd);
      }).catch(function (e) { setIngestRes(errText(e)); }).finally(function () { setIngestBusy(false); });
    }

    return h("div", null,
      h(Panel, { title: "Compressed local knowledge base" },
        h("div", { className: "flex flex-wrap gap-2 items-end" },
          h("div", { className: "flex flex-col gap-1 w-32" },
            h(Label, { className: "text-xs" }, "Max docs"),
            h(Input, { type: "number", min: 1, max: 500, value: maxDocs, onChange: function (e) { setMaxDocs(e.target.value); } })
          ),
          h(Button, { onClick: ingest, disabled: ingestBusy }, ingestBusy ? "Ingesting…" : "Ingest docs")
        ),
        h("div", { className: "flex flex-wrap gap-2" },
          h(Button, { onClick: function () { setCmd("stats"); load("stats"); } }, "Stats"),
          h(Button, { onClick: function () { setCmd("list"); load("list"); } }, "List documents")
        ),
        err ? h(Msg, { text: err, ok: false }) : null,
        ingestRes ? h(Msg, { text: ingestRes, ok: !/failed|error|not found/i.test(ingestRes) }) : null,
        busy ? h("div", { className: "text-sm opacity-70" }, "Loading…") : null,
        res ? h(Pre, null, res.text || JSON.stringify(res, null, 2)) : null
      )
    );
  }

  // ---------------------------------------------------------------- Tokens
  function TokensTab() {
    const [status, setStatus] = useState(null);
    const [usage, setUsage] = useState(null);
    const [err, setErr] = useState("");
    const [msg, setMsg] = useState("");
    const [busy, setBusy] = useState(false);

    function load() {
      setErr("");
      Promise.all([
        fetchJSON("/api/plugins/powerkit/tokens/status").then(setStatus).catch(function (e) { setErr(errText(e)); }),
        fetchJSON("/api/plugins/powerkit/usage").then(setUsage).catch(function () { setUsage(null); }),
      ]);
    }
    useEffect(function () { load(); }, []);

    function toggle(action) {
      setBusy(true); setMsg(""); setErr("");
      fetchJSON("/api/plugins/powerkit/tokens/" + action, { method: "POST", body: {} }).then(function (d) {
        setMsg(d.text || (d.ok ? "tokens " + action + " complete" : d.error || "failed"));
        load();
      }).catch(function (e) { setErr(errText(e)); }).finally(function () { setBusy(false); });
    }

    const state = status && (status.state || (status.marker && status.marker.state));
    const report = usage && usage.ok ? usage.report : null;
    const daily = report && Array.isArray(report.daily) ? report.daily : [];
    const maxTok = daily.reduce(function (m, d) { return Math.max(m, d.total_tokens || 0); }, 1);
    return h("div", null,
      h(Panel, { title: "Token usage switch" },
        h("div", { className: "flex items-center gap-2" },
          h("span", { className: "text-sm" }, "State:"),
          h(Pill, { ok: !state || state === "on" }, state ? String(state).toUpperCase() : "UNKNOWN")
        ),
        h("div", { className: "flex flex-wrap gap-2" },
          h(Button, { onClick: function () { toggle("on"); }, disabled: busy }, "Turn ON (restore model)"),
          h(Button, { onClick: function () { toggle("off"); }, disabled: busy }, "Turn OFF (stop metered calls)"),
          h(Button, { onClick: load, disabled: busy }, "Refresh")
        ),
        err ? h(Msg, { text: err, ok: false }) : null,
        msg ? h(Msg, { text: msg, ok: true }) : null,
        status && status.text ? h("div", { className: "text-xs whitespace-pre-wrap opacity-80" }, status.text) : null
      ),
      h(Panel, { title: "Usage (14 days)" },
        !report ? h("div", { className: "text-sm opacity-70" }, usage && usage.error ? usage.error : "No usage report yet.") : h("div", null,
          report.all_time ? h("div", { className: "grid grid-cols-2 gap-2 text-sm mb-3" },
            h("div", null, "Total tokens: ", h("b", null, Number(report.all_time.total_tokens || 0).toLocaleString())),
            h("div", null, "Total cost: $", h("b", null, Number(report.all_time.total_cost_usd || 0).toFixed(2)))
          ) : null,
          h("div", { className: "flex items-end gap-1 h-36 border-b border-white/10 pb-1 overflow-x-auto" },
            daily.map(function (d) {
              const pct = Math.max(2, Math.round(((d.total_tokens || 0) / maxTok) * 100));
              return h("div", { key: d.day, title: d.day + ": " + d.total_tokens + " tokens, $" + (d.total_cost_usd || 0).toFixed(2), style: { flex: "1 0 14px", display: "flex", flexDirection: "column", alignItems: "center", justifyContent: "flex-end", height: "100%" } },
                h("div", { style: { width: "100%", maxWidth: 26, height: pct + "%", background: "var(--color-primary, #8b5cf6)", borderRadius: "4px 4px 0 0", opacity: d.total_tokens ? 0.9 : 0.2 } }),
                h("div", { style: { fontSize: 9, opacity: 0.6, marginTop: 2 } }, (d.day || "").slice(5))
              );
            })
          ),
          h("div", { className: "text-xs opacity-60 mt-2" }, "Generated: " + (report.generated_at || "—") + " · window " + (report.window_days || 14) + " days")
        )
      )
    );
  }

  // ----------------------------------------------------------- Tiny models
  function TinyTab() {
    const [status, setStatus] = useState(null);
    const [err, setErr] = useState("");
    const [msg, setMsg] = useState("");
    const [busy, setBusy] = useState("");
    const [out, setOut] = useState("");
    const [verify, setVerify] = useState(null);
    const [quant, setQuant] = useState(null);
    const [quantPack, setQuantPack] = useState("");
    const [quantBits, setQuantBits] = useState("4");

    const [compoundName, setCompoundName] = useState("");
    const [compoundPacks, setCompoundPacks] = useState("");
    const [compoundForce, setCompoundForce] = useState(false);

    const [seatsText, setSeatsText] = useState("");
    const [vram, setVram] = useState("");
    const [waitReady, setWaitReady] = useState("30");
    const [stopName, setStopName] = useState("");
    const [seatPlan, setSeatPlan] = useState("");

    const [teachProfile, setTeachProfile] = useState("");
    const [distillName, setDistillName] = useState("distill-build");
    const [distillScope, setDistillScope] = useState("all");
    const [distillMax, setDistillMax] = useState("300");
    const [distillPacks, setDistillPacks] = useState("");
    const [distillSkills, setDistillSkills] = useState("");
    const [distillOut, setDistillOut] = useState("");

    function load() {
      setErr("");
      fetchJSON("/api/plugins/powerkit/tiny-status").then(function (d) {
        setStatus(d);
        if (d.packs && d.packs.length && !quantPack) setQuantPack(d.packs[0].pack_id || "");
        if (d.compounds && d.compounds.length && !compoundName) setCompoundName("");
      }).catch(function (e) { setErr(errText(e)); });
    }
    useEffect(function () { load(); const t = setInterval(load, 45000); return function () { clearInterval(t); }; }, []);

    function run(label, path, opts, onDone) {
      setBusy(label); setMsg(""); setErr("");
      fetchJSON(path, opts).then(function (d) {
        const text = d.text || d.error || JSON.stringify(d);
        setOut(text);
        setMsg((d.ok ? label + " ok" : label + " failed") + (d.out ? " — " + d.out : ""));
        if (onDone) onDone(d);
        load();
      }).catch(function (e) { setErr(errText(e)); }).finally(function () { setBusy(""); });
    }

    function parseSeats() {
      return seatsText.split(/[\n,]+/).map(function (s) { return s.trim(); }).filter(Boolean);
    }

    function buildCompound() {
      const packs = compoundPacks.split(",").map(function (s) { return s.trim(); }).filter(Boolean);
      if (!compoundName.trim() || packs.length < 2) { setErr("Compound needs a name and at least two comma-separated pack ids."); return; }
      run("Build compound", "/api/plugins/powerkit/tiny-compound", { method: "POST", body: { name: compoundName.trim(), packs: packs, force: compoundForce } });
    }

    function doQuant() {
      if (!quantPack.trim()) { setErr("Choose a pack id for quant estimate."); return; }
      setBusy("quant"); setErr("");
      fetchJSON("/api/plugins/powerkit/tiny/quant-estimate?pack=" + encodeURIComponent(quantPack.trim()) + "&bits=" + encodeURIComponent(quantBits)).then(function (d) {
        setQuant(d); setOut(d.ok ? JSON.stringify(d.estimate, null, 2) : (d.error || "estimator failed"));
      }).catch(function (e) { setErr(errText(e)); }).finally(function () { setBusy(""); });
    }

    function seatAction(which) {
      const seats = parseSeats();
      if (!seats.length) { setErr("Add at least one seat: NAME=MODEL[:PORT]"); return; }
      const body = { seats: seats };
      if (vram.trim()) body.vram_mb = parseInt(vram, 10);
      if (which === "start" && waitReady.trim()) body.wait_ready = parseInt(waitReady, 10);
      const path = "/api/plugins/powerkit/tiny/seats/" + which;
      setBusy(which); setErr(""); setMsg("");
      fetchJSON(path, { method: "POST", body: body }).then(function (d) {
        const text = d.text || d.error || JSON.stringify(d);
        if (which === "plan") setSeatPlan(text);
        setOut(text);
        setMsg(d.ok ? "Seats " + which + " ok" : "Seats " + which + " failed");
        load();
      }).catch(function (e) { setErr(errText(e)); }).finally(function () { setBusy(""); });
    }

    function stopSeats() {
      const body = {};
      if (stopName.trim()) body.name = stopName.trim();
      run("Stop seats", "/api/plugins/powerkit/tiny/seats/stop", { method: "POST", body: body });
    }

    function doDistill() {
      const body = { name: distillName.trim() || "distill-build", scope: distillScope };
      if (distillMax.trim()) body.max_conversations = parseInt(distillMax, 10);
      if (distillPacks.trim()) body.packs = distillPacks.trim();
      if (distillSkills.trim()) body.skills = distillSkills.trim();
      setBusy("distill"); setErr(""); setMsg("");
      fetchJSON("/api/plugins/powerkit/tiny/distill", { method: "POST", body: body }).then(function (d) {
        setDistillOut(d.out || "");
        setOut(d.text || d.error || "");
        setMsg(d.ok ? "Distill build ok" : "Distill build failed");
      }).catch(function (e) { setErr(errText(e)); }).finally(function () { setBusy(""); });
    }

    const packs = status && Array.isArray(status.packs) ? status.packs : [];
    const compounds = status && Array.isArray(status.compounds) ? status.compounds : [];
    const seats = status && Array.isArray(status.seats) ? status.seats : [];
    return h("div", null,
      err ? h(Msg, { text: err, ok: false }) : null,
      msg ? h(Msg, { text: msg, ok: !/failed/i.test(msg) }) : null,
      h(Panel, { title: "LittleBit overview" },
        h("div", { className: "flex flex-wrap gap-2" },
          h(Button, { onClick: load }, "Refresh"),
          h(Button, { onClick: function () { setBusy("verify"); fetchJSON("/api/plugins/powerkit/tiny/verify").then(function (d) { setVerify(d); setOut(d.error || JSON.stringify(d.report || d, null, 2)); setMsg(d.ok ? "Packs verify ok" : "Packs verify failed"); }).catch(function (e) { setErr(errText(e)); }).finally(function () { setBusy(""); }); } }, busy === "verify" ? "Verifying…" : "Verify packs"),
          h(Button, { onClick: function () { setBusy("packs"); fetchJSON("/api/plugins/powerkit/tiny/packs").then(function (d) { setOut(d.error || JSON.stringify(d, null, 2)); }).catch(function (e) { setErr(errText(e)); }).finally(function () { setBusy(""); }); } }, "List packs")
        ),
        status ? h("div", { className: "grid grid-cols-2 sm:grid-cols-4 gap-2 text-sm" },
          h("div", null, "Packs: ", h("b", null, status.packs_count || packs.length)),
          h("div", null, "Compounds: ", h("b", null, compounds.length)),
          h("div", null, "Seats: ", h("b", null, (status.seats_up || 0) + "/" + (status.seats_count || seats.length) + " up")),
          h("div", null, "State: ", h("b", null, status.ok ? "ok" : "errors"))
        ) : h("div", { className: "text-sm opacity-70" }, "Loading LittleBit status…"),
        status && status.errors && status.errors.length ? h("div", { className: "text-xs text-red-400" }, status.errors.join(" · ")) : null,
        verify && verify.ok && verify.report ? h("div", { className: "text-sm" }, "Verified " + (verify.report.pack_count || 0) + " pack(s): " + (verify.report.ok ? "all ok" : "issues found")) : null
      ),
      h(Panel, { title: "Packs" },
        packs.length ? packs.map(function (p) {
          return h("div", { key: p.pack_id || p.name, className: "flex flex-wrap items-center justify-between gap-2 text-sm border-b border-white/10 pb-1" },
            h("span", null, h("b", null, p.pack_id), " — ", p.name || ""),
            h("span", { className: "text-xs opacity-70" }, (p.skill_count || 0) + " skills · " + (p.example_count || 0) + " examples")
          );
        }) : h("div", { className: "text-sm opacity-70" }, "No packs listed yet."),
        h("div", { className: "flex flex-wrap gap-2 items-end mt-1" },
          h("div", { className: "flex flex-col gap-1 flex-1 min-w-[180px]" },
            h(Label, { className: "text-xs" }, "Teach: build a pack from a Hermes profile"),
            h(Input, { placeholder: "profile name (e.g. web-builder)", value: teachProfile, onChange: function (e) { setTeachProfile(e.target.value); } })
          ),
          h(Button, { onClick: function () { if (!teachProfile.trim()) { setErr("Enter a profile name to teach."); return; } run("Teach profile", "/api/plugins/powerkit/tiny/teach", { method: "POST", body: { profile: teachProfile.trim() } }); }, disabled: busy === "Teach profile" }, busy === "Teach profile" ? "Building pack…" : "Teach packs from profile")
        )
      ),
      h(Panel, { title: "Compound packs" },
        compounds.length ? compounds.map(function (c) {
          return h("div", { key: c.pack_id, className: "text-sm flex flex-wrap justify-between gap-2 border-b border-white/10 pb-1" },
            h("span", null, h("b", null, c.pack_id), " — ", c.name || "", " ← ", (c.sources || []).join(", ")),
            h("span", { className: "text-xs opacity-70" }, (c.skill_count || 0) + " skills · " + (c.example_count || 0) + " examples · " + (c.review_status || "unknown"))
          );
        }) : h("div", { className: "text-sm opacity-70" }, "No compound packs yet."),
        h("div", { className: "flex flex-wrap gap-2 items-end" },
          h("div", { className: "flex flex-col gap-1 flex-1 min-w-[160px]" },
            h(Label, { className: "text-xs" }, "Compound name"),
            h(Input, { placeholder: "e.g. builder-mix", value: compoundName, onChange: function (e) { setCompoundName(e.target.value); } })
          ),
          h("div", { className: "flex flex-col gap-1 flex-[2] min-w-[200px]" },
            h(Label, { className: "text-xs" }, "Source packs (comma separated, 2+)"),
            h(Input, { placeholder: "web-builder,repo-engineer", value: compoundPacks, onChange: function (e) { setCompoundPacks(e.target.value); } })
          ),
          h("label", { className: "flex items-center gap-2 text-xs" },
            h(Checkbox, { checked: compoundForce, onCheckedChange: setCompoundForce }), "Force rebuild"
          ),
          h(Button, { onClick: buildCompound, disabled: busy === "Build compound" }, busy === "Build compound" ? "Building…" : "Build compound")
        ),
        h("div", { className: "flex flex-wrap gap-2 items-end mt-1" },
          h("div", { className: "flex flex-col gap-1 flex-1 min-w-[160px]" },
            h(Label, { className: "text-xs" }, "Quant estimate pack"),
            h(Input, { placeholder: "compound pack id", value: quantPack, onChange: function (e) { setQuantPack(e.target.value); } })
          ),
          h("div", { className: "flex flex-col gap-1 w-28" },
            h(Label, { className: "text-xs" }, "Bits"),
            h(Select, { value: quantBits, onChange: setQuantBits, options: ["2", "3", "4", "5", "6", "8"].map(function (b) { return { value: b, label: b + "-bit" }; }) })
          ),
          h(Button, { onClick: doQuant, disabled: busy === "quant" }, busy === "quant" ? "Estimating…" : "Quant estimate")
        ),
        quant && quant.ok ? h(Pre, null, JSON.stringify(quant.estimate, null, 2)) : null
      ),
      h(Panel, { title: "Multi-seat tiny models" },
        seats.length ? seats.map(function (s) {
          return h("div", { key: s.name || s.port, className: "text-sm flex flex-wrap justify-between gap-2 border-b border-white/10 pb-1" },
            h("span", null, h("b", null, s.name), " — ", s.model || "", " · :", s.port, " · ", s.url || ""),
            h(Pill, { ok: !!s.up }, s.up ? "up" : (s.status || "down"))
          );
        }) : h("div", { className: "text-sm opacity-70" }, "No seats recorded."),
        h("div", { className: "flex flex-col gap-1" },
          h(Label, { className: "text-xs" }, "Seats (one per line: NAME=MODEL[:PORT])"),
          h("textarea", { rows: 3, value: seatsText, onChange: function (e) { setSeatsText(e.target.value); }, placeholder: "tiny=local/model.gguf", style: { width: "100%", padding: 10, borderRadius: 8, border: "1px solid var(--color-border, #444)", background: "transparent", color: "inherit", fontFamily: "ui-monospace, monospace" } })
        ),
        h("div", { className: "flex flex-wrap gap-2 items-end" },
          h("div", { className: "flex flex-col gap-1 w-32" },
            h(Label, { className: "text-xs" }, "VRAM MB (opt)"),
            h(Input, { type: "number", value: vram, onChange: function (e) { setVram(e.target.value); } })
          ),
          h("div", { className: "flex flex-col gap-1 w-32" },
            h(Label, { className: "text-xs" }, "Wait ready s"),
            h(Input, { type: "number", value: waitReady, onChange: function (e) { setWaitReady(e.target.value); } })
          ),
          h(Button, { onClick: function () { seatAction("plan"); }, disabled: busy === "plan" }, busy === "plan" ? "Planning…" : "Plan"),
          h(Button, { onClick: function () { seatAction("start"); }, disabled: busy === "start" }, busy === "start" ? "Starting…" : "Start seats")
        ),
        h("div", { className: "flex flex-wrap gap-2 items-end" },
          h("div", { className: "flex flex-col gap-1 flex-1 min-w-[160px]" },
            h(Label, { className: "text-xs" }, "Stop one seat (blank = all)"),
            h(Input, { placeholder: "seat name", value: stopName, onChange: function (e) { setStopName(e.target.value); } })
          ),
          h(Button, { onClick: stopSeats, disabled: busy === "Stop seats" }, busy === "Stop seats" ? "Stopping…" : "Stop")
        ),
        seatPlan ? h(Pre, null, seatPlan) : null
      ),
      h(Panel, { title: "Distill / dataset build" },
        h("div", { className: "flex flex-wrap gap-2 items-end" },
          h("div", { className: "flex flex-col gap-1 w-40" },
            h(Label, { className: "text-xs" }, "Output name"),
            h(Input, { value: distillName, onChange: function (e) { setDistillName(e.target.value); } })
          ),
          h("div", { className: "flex flex-col gap-1 w-32" },
            h(Label, { className: "text-xs" }, "Scope"),
            h(Select, { value: distillScope, onChange: setDistillScope, options: [{ value: "all", label: "All" }, { value: "parts", label: "Parts" }, { value: "focused", label: "Focused" }] })
          ),
          h("div", { className: "flex flex-col gap-1 w-32" },
            h(Label, { className: "text-xs" }, "Max convos"),
            h(Input, { type: "number", value: distillMax, onChange: function (e) { setDistillMax(e.target.value); } })
          ),
          h("div", { className: "flex flex-col gap-1 flex-1 min-w-[160px]" },
            h(Label, { className: "text-xs" }, "Packs (opt, comma)"),
            h(Input, { value: distillPacks, onChange: function (e) { setDistillPacks(e.target.value); } })
          )
        ),
        h("div", { className: "flex flex-wrap gap-2 items-end" },
          h("div", { className: "flex flex-col gap-1 flex-1 min-w-[200px]" },
            h(Label, { className: "text-xs" }, "Skills (opt, comma)"),
            h(Input, { value: distillSkills, onChange: function (e) { setDistillSkills(e.target.value); } })
          ),
          h(Button, { onClick: doDistill, disabled: busy === "distill" }, busy === "distill" ? "Building dataset…" : "Build distill dataset")
        ),
        distillOut ? h("div", { className: "text-xs font-mono break-all opacity-80" }, "Dataset: " + distillOut) : null
      ),
      out ? h(Panel, { title: "Output" }, h(Pre, null, out)) : null
    );
  }

  // --------------------------------------------------------- Subscriptions
  function SubscriptionsTab() {
    const [subs, setSubs] = useState(null);
    const [err, setErr] = useState("");
    const [loading, setLoading] = useState(false);
    function load() {
      setLoading(true); setErr("");
      fetchJSON("/api/plugins/powerkit/subscriptions").then(setSubs).catch(function (e) { setErr(errText(e)); }).finally(function () { setLoading(false); });
    }
    useEffect(function () { load(); }, []);
    const list = subs && Array.isArray(subs.subscriptions) ? subs.subscriptions : [];
    return h("div", null,
      h("div", { className: "flex gap-2 items-center" },
        h(Button, { onClick: load, disabled: loading }, loading ? "Loading…" : "Refresh subscriptions")
      ),
      err ? h(Msg, { text: err, ok: false }) : null,
      subs && !subs.ok ? h(Msg, { text: subs.error || "subscriptions failed", ok: false }) : null,
      list.map(function (s) {
        const authOk = s.auth && (s.auth.present || !s.auth_required);
        return h(Panel, { key: s.id || s.name, title: s.name + (s.vendor ? " — " + s.vendor : "") },
          h("div", { className: "flex flex-wrap gap-2 items-center" },
            h(Pill, { ok: !!s.installed }, s.installed ? "installed" : "not installed"),
            h(Pill, { ok: !!authOk }, authOk ? "auth present" : "needs login"),
            s.is_hermes_default ? h(Pill, { ok: true }, "Hermes default") : null
          ),
          h(Row, { label: "Provider / model", value: (s.hermes_provider || "—") + " / " + (s.default_model || "—") }),
          h(Row, { label: "Version", value: s.version || "—" }),
          h(Row, { label: "State", value: s.setup_state || "—" }),
          s.login_cmd ? h("div", { className: "text-xs font-mono opacity-80" }, "login: " + s.login_cmd) : null,
          s.note ? h("div", { className: "text-xs opacity-70" }, s.note) : null
        );
      }),
      subs && subs.ok && !list.length ? h("div", { className: "text-sm opacity-70" }, "No subscription CLIs discovered.") : null
    );
  }

  // ---------------------------------------------------------- Free Council
  function FreeCouncilSection() {
    const [seats, setSeats] = useState(null);
    const [err, setErr] = useState("");
    const [msg, setMsg] = useState("");
    const [busy, setBusy] = useState(false);
    function load() {
      setErr("");
      fetchJSON("/api/plugins/powerkit/free-council/seats").then(setSeats).catch(function (e) { setErr(errText(e)); });
    }
    useEffect(function () { load(); }, []);
    function refreshDaily() {
      setBusy(true); setMsg("");
      fetchJSON("/api/plugins/powerkit/free-council/daily", { method: "POST", body: {} }).then(function (d) {
        setMsg(d.text || d.error || "");
        load();
      }).catch(function (e) { setErr(errText(e)); }).finally(function () { setBusy(false); });
    }
    const list = seats && Array.isArray(seats.seats) ? seats.seats : [];
    const ready = list.filter(function (s) { return s.ready; }).length;
    return h("div", null,
      h("div", { className: "flex flex-wrap gap-2 items-center" },
        h(Button, { onClick: load }, "Refresh seats"),
        h(Button, { onClick: refreshDaily, disabled: busy }, busy ? "Refreshing daily…" : "Refresh daily")
      ),
      err ? h(Msg, { text: err, ok: false }) : null,
      msg ? h(Pre, null, msg) : null,
      seats && seats.state ? h("div", { className: "text-xs opacity-70" }, "Last refresh: " + (seats.state.last_refresh || "—") + " · ready " + ready + " of " + list.length) : null,
      list.map(function (s) {
        return h(Panel, { key: s.provider || s.name, title: (s.name || s.provider) },
          h("div", { className: "flex flex-wrap gap-2 items-center" },
            h(Pill, { ok: !!s.ready }, s.ready ? "READY" : (s.reason || "missing key")),
            s.profile ? h("span", { className: "text-xs font-mono" }, "profile: " + s.profile) : null,
            s.key_source ? h("span", { className: "text-xs opacity-70" }, s.key_source) : null
          ),
          s.models && s.models.length ? h("div", { className: "text-xs opacity-80 break-words" }, "models: " + s.models.join(", ")) : null
        );
      }),
      seats && seats.ok && !list.length ? h("div", { className: "text-sm opacity-70" }, "No seats saved yet — run free-council seats list.") : null
    );
  }

  // ------------------------------------------------------------ Main page
  const TABS = [
    { id: "status", label: "Status" },
    { id: "knowledge", label: "Knowledge" },
    { id: "tokens", label: "Tokens & usage" },
    { id: "tiny", label: "Tiny models" },
    { id: "subscriptions", label: "Subscriptions" },
    { id: "council", label: "Free council" },
  ];

  function PowerkitPage() {
    const [tab, setTab] = useState("status");
    return h("div", { className: "h-full overflow-auto p-3 flex flex-col gap-2" },
      h("div", { className: "flex flex-col gap-1" },
        h("div", { className: "text-lg font-semibold" }, "Hermes Powerkit"),
        h("div", { className: "text-xs opacity-70" }, "Stack health, knowledge, token switch, LittleBit tiny models, subscriptions and free council — all inside Hermes.")
      ),
      h("div", { className: "flex flex-wrap gap-2" },
        TABS.map(function (t) {
          const active = tab === t.id;
          return h(Button, {
            key: t.id,
            onClick: function () { setTab(t.id); },
            className: "min-h-[44px] px-4 text-sm rounded-lg " + (active ? "bg-white/15 font-semibold" : ""),
            style: active ? { outline: "2px solid var(--color-primary, #8b5cf6)" } : {},
          }, t.label);
        })
      ),
      tab === "status" ? h(StatusTab, null) : null,
      tab === "knowledge" ? h(KnowledgeTab, null) : null,
      tab === "tokens" ? h(TokensTab, null) : null,
      tab === "tiny" ? h(TinyTab, null) : null,
      tab === "subscriptions" ? h(SubscriptionsTab, null) : null,
      tab === "council" ? h(FreeCouncilSection, null) : null
    );
  }

  window.__HERMES_PLUGINS__.register("powerkit", PowerkitPage);
})();
