/**
 * Hermes Powerkit — native desktop plugin (in-app, no iframe, no external URL).
 * UI only: every action goes through ctx.rest('/…') to /api/plugins/powerkit/*,
 * which runs the installed Rust binaries with fixed argv and timeouts.
 */

import {
  PALETTE_AREA,
  ROUTES_AREA,
  SIDEBAR_NAV_AREA,
  STATUSBAR_AREAS,
  Tip,
  haptic,
  host
} from '@hermes/plugin-sdk'
import { createElement as h, useEffect, useState } from 'react'

const ID = 'powerkit'
const WRAP = 'h-full overflow-auto p-3 flex flex-col gap-3 text-sm'
const CARD = 'rounded-lg border border-(--ui-stroke-secondary) p-3 flex flex-col gap-2'
const BTN = 'min-h-[40px] rounded-md border border-(--ui-stroke-secondary) px-3 py-1.5 text-sm hover:bg-(--chrome-action-hover) disabled:opacity-50'
const BTN_PRIMARY = 'min-h-[44px] rounded-md px-4 py-2 text-sm font-semibold text-white disabled:opacity-50'
const INPUT = 'min-h-[40px] w-full rounded-md border border-(--ui-stroke-secondary) bg-transparent px-2 py-1.5 text-sm text-foreground'
const MUTED = 'text-xs text-(--ui-text-tertiary)'
const MONO = 'font-mono text-xs break-all'

function errText(e) {
  if (!e) return ''
  return typeof e === 'string' ? e : e.message || String(e)
}

function Panel({ title, children }) {
  return h('div', { className: CARD },
    title ? h('div', { className: 'text-sm font-semibold' }, title) : null,
    children
  )
}

function Btn({ children, onClick, disabled, primary }) {
  return h('button', {
    type: 'button',
    disabled,
    onClick,
    className: primary ? BTN_PRIMARY : BTN,
    style: primary ? { background: 'var(--ui-accent)' } : undefined,
    children
  })
}

function Pre({ children }) {
  return h('pre', {
    className: 'whitespace-pre-wrap break-words rounded-md border border-(--ui-stroke-secondary) p-2 text-xs',
    style: { fontFamily: 'ui-monospace, monospace', maxHeight: 320, overflow: 'auto' },
    children
  })
}

function Pill({ ok, children }) {
  return h('span', {
    className: 'inline-flex items-center rounded px-1.5 py-0.5 text-[0.7rem] ' + (ok ? 'bg-emerald-500/15 text-emerald-300' : 'bg-red-500/15 text-red-300'),
    children
  })
}

function Row({ label, value }) {
  return h('div', { className: 'flex flex-wrap items-center justify-between gap-2' },
    h('span', { className: MUTED }, label),
    h('span', { className: MONO }, value == null ? '—' : String(value))
  )
}

function Msg({ text, ok }) {
  if (!text) return null
  return h('div', { className: 'rounded-md px-2 py-1.5 text-xs ' + (ok ? 'bg-emerald-500/10 text-emerald-200' : 'bg-red-500/10 text-red-200') }, text)
}

function StatusTab({ rest }) {
  const [data, setData] = useState(null)
  const [err, setErr] = useState('')
  const [busy, setBusy] = useState(false)
  const [doctorText, setDoctorText] = useState('')
  const [doctorBusy, setDoctorBusy] = useState(false)

  function load() {
    setBusy(true); setErr('')
    rest('/status').then(setData).catch(e => setErr(errText(e))).finally(() => setBusy(false))
  }
  useEffect(() => {
    load()
    const t = setInterval(load, 30000)
    return () => clearInterval(t)
  }, [])

  function doctor() {
    setDoctorBusy(true); setDoctorText('')
    rest('/doctor').then(d => setDoctorText(d.text || d.error || '')).catch(e => setDoctorText(errText(e))).finally(() => setDoctorBusy(false))
  }

  const stack = data && data.stack
  return h('div', { className: 'flex flex-col gap-3' },
    h('div', { className: 'flex flex-wrap gap-2' },
      h(Btn, { onClick: load, disabled: busy, children: busy ? 'Checking…' : 'Refresh status' }),
      h(Btn, { onClick: doctor, disabled: doctorBusy, children: doctorBusy ? 'Running doctor…' : 'Run doctor' })
    ),
    err ? h(Msg, { text: err, ok: false }) : null,
    data && data.ok ? h(Panel, { title: 'Stack health' },
      h(Row, { label: 'Overall', value: stack && stack.ok ? 'ok' : 'attention needed' }),
      h(Row, { label: 'Profiles', value: stack ? stack.profiles : '—' }),
      h(Row, { label: 'LittleBit packs', value: stack ? (stack.packs_ok ? 'verified' : 'not ok') + ' (' + (stack.packs_count || 0) + ')' : '—' }),
      stack && stack.packs_detail ? h('div', { className: MUTED }, stack.packs_detail) : null
    ) : null,
    data && !data.ok ? h(Msg, { text: data.error || 'status failed', ok: false }) : null,
    stack && Array.isArray(stack.binaries) ? h(Panel, { title: 'Binaries' },
      stack.binaries.map(b => h('div', { key: b.name, className: 'flex flex-wrap justify-between gap-1' },
        h('span', null, b.name + (b.required ? '' : ' (optional)')),
        h('span', { className: 'text-xs font-mono text-right ' + (b.ok ? 'text-emerald-300' : 'text-red-300') }, (b.ok ? 'ok ' : 'missing ') + (b.detail || ''))
      ))
    ) : null,
    stack && Array.isArray(stack.services) ? h(Panel, { title: 'Services' },
      stack.services.map(s => h('div', { key: s.name, className: 'flex items-center justify-between gap-2' },
        h('span', null, s.name), h(Pill, { ok: s.ok, children: s.detail || (s.ok ? 'ok' : 'down') })
      ))
    ) : null,
    stack && Array.isArray(stack.hubs) ? h(Panel, { title: 'Hubs' },
      stack.hubs.map(hub => h('div', { key: hub.name, className: 'flex flex-col gap-0.5' },
        h('div', { className: 'flex items-center justify-between gap-2' }, h('span', null, hub.name), h(Pill, { ok: hub.ok, children: hub.ok ? 'ok' : 'down' })),
        h('div', { className: MUTED + ' font-mono break-all' }, hub.detail || '')
      ))
    ) : null,
    doctorText ? h(Panel, { title: 'Doctor output' }, h(Pre, { children: doctorText })) : null
  )
}

function KnowledgeTab({ rest }) {
  const [text, setText] = useState('')
  const [res, setRes] = useState(null)
  const [err, setErr] = useState('')
  const [busy, setBusy] = useState(false)
  const [maxDocs, setMaxDocs] = useState('50')
  const [msg, setMsg] = useState('')

  function load(cmd) {
    setBusy(true); setErr('')
    rest('/knowledge?cmd=' + encodeURIComponent(cmd)).then(d => { setRes(d); setText(d.text || '') }).catch(e => setErr(errText(e))).finally(() => setBusy(false))
  }
  useEffect(() => { load('stats') }, [])

  function ingest() {
    const n = parseInt(maxDocs, 10)
    if (!(n >= 1 && n <= 500)) { setErr('max docs must be 1–500'); return }
    setBusy(true); setErr(''); setMsg('')
    rest('/knowledge/ingest', { method: 'POST', body: { max_docs: n } }).then(d => {
      setMsg(d.text || (d.ok ? 'ingest complete' : d.error || 'failed'))
      setText(d.text || '')
      load('stats')
    }).catch(e => setMsg(errText(e))).finally(() => setBusy(false))
  }

  return h('div', { className: 'flex flex-col gap-3' },
    h(Panel, { title: 'Compressed local knowledge base' },
      h('div', { className: 'flex flex-wrap gap-2 items-end' },
        h('div', { className: 'flex flex-col gap-1 w-28' },
          h('label', { className: MUTED }, 'Max docs'),
          h('input', { type: 'number', min: 1, max: 500, value: maxDocs, onChange: e => setMaxDocs(e.target.value), className: INPUT })
        ),
        h(Btn, { onClick: ingest, disabled: busy, children: busy ? 'Ingesting…' : 'Ingest docs' }),
        h(Btn, { onClick: () => load('stats'), children: 'Stats', disabled: busy }),
        h(Btn, { onClick: () => load('list'), children: 'List documents', disabled: busy })
      ),
      err ? h(Msg, { text: err, ok: false }) : null,
      msg ? h(Msg, { text: msg, ok: !/failed|error|not found/i.test(msg) }) : null,
      busy ? h('div', { className: MUTED }, 'Loading…') : null,
      text || res ? h(Pre, { children: text || JSON.stringify(res, null, 2) }) : null
    )
  )
}

function TokensTab({ rest }) {
  const [status, setStatus] = useState(null)
  const [usage, setUsage] = useState(null)
  const [err, setErr] = useState('')
  const [msg, setMsg] = useState('')
  const [busy, setBusy] = useState(false)

  function load() {
    setErr('')
    rest('/tokens/status').then(setStatus).catch(e => setErr(errText(e)))
    rest('/usage').then(setUsage).catch(() => setUsage(null))
  }
  useEffect(() => { load() }, [])

  function toggle(action) {
    setBusy(true); setMsg(''); setErr('')
    rest('/tokens/' + action, { method: 'POST', body: {} }).then(d => {
      setMsg(d.text || (d.ok ? 'tokens ' + action + ' complete' : d.error || 'failed'))
      load()
    }).catch(e => setErr(errText(e))).finally(() => setBusy(false))
  }

  const state = status && (status.state || (status.marker && status.marker.state))
  const report = usage && usage.ok ? usage.report : null
  const daily = report && Array.isArray(report.daily) ? report.daily : []
  const maxTok = daily.reduce((m, d) => Math.max(m, d.total_tokens || 0), 1)
  return h('div', { className: 'flex flex-col gap-3' },
    h(Panel, { title: 'Token usage switch' },
      h('div', { className: 'flex items-center gap-2' },
        h('span', null, 'State:'),
        h(Pill, { ok: !state || state === 'on', children: state ? String(state).toUpperCase() : 'UNKNOWN' })
      ),
      h('div', { className: 'flex flex-wrap gap-2' },
        h(Btn, { onClick: () => toggle('on'), disabled: busy, children: 'Turn ON (restore model)' }),
        h(Btn, { onClick: () => toggle('off'), disabled: busy, children: 'Turn OFF (stop metered calls)' }),
        h(Btn, { onClick: load, disabled: busy, children: 'Refresh' })
      ),
      err ? h(Msg, { text: err, ok: false }) : null,
      msg ? h(Msg, { text: msg, ok: true }) : null,
      status && status.text ? h('div', { className: MUTED + ' whitespace-pre-wrap' }, status.text) : null
    ),
    h(Panel, { title: 'Usage (14 days)' },
      !report ? h('div', { className: MUTED }, usage && usage.error ? usage.error : 'No usage report yet.') : h('div', { className: 'flex flex-col gap-2' },
        report.all_time ? h('div', { className: 'flex flex-wrap gap-4' },
          h('div', null, 'Total tokens: ', h('b', null, Number(report.all_time.total_tokens || 0).toLocaleString())),
          h('div', null, 'Total cost: $', h('b', null, Number(report.all_time.total_cost_usd || 0).toFixed(2)))
        ) : null,
        h('div', { className: 'flex items-end gap-1 h-32 border-b border-(--ui-stroke-secondary) pb-1 overflow-x-auto' },
          daily.map(d => {
            const pct = Math.max(2, Math.round(((d.total_tokens || 0) / maxTok) * 100))
            return h('div', {
              key: d.day,
              title: d.day + ': ' + d.total_tokens + ' tokens, $' + (d.total_cost_usd || 0).toFixed(2),
              style: { flex: '1 0 12px', display: 'flex', flexDirection: 'column', alignItems: 'center', justifyContent: 'flex-end', height: '100%' }
            },
              h('div', { style: { width: '100%', maxWidth: 24, height: pct + '%', background: 'var(--ui-accent)', borderRadius: '3px 3px 0 0', opacity: d.total_tokens ? 0.9 : 0.2 } }),
              h('div', { style: { fontSize: 9, opacity: 0.6, marginTop: 2 } }, (d.day || '').slice(5))
            )
          })
        ),
        h('div', { className: MUTED }, 'Generated: ' + (report.generated_at || '—') + ' · window ' + (report.window_days || 14) + ' days')
      )
    )
  )
}

function TinyTab({ rest }) {
  const [status, setStatus] = useState(null)
  const [err, setErr] = useState('')
  const [msg, setMsg] = useState('')
  const [busy, setBusy] = useState('')
  const [out, setOut] = useState('')

  const [compoundName, setCompoundName] = useState('')
  const [compoundPacks, setCompoundPacks] = useState('')
  const [compoundForce, setCompoundForce] = useState(false)
  const [quantPack, setQuantPack] = useState('')
  const [quantBits, setQuantBits] = useState('4')
  const [quantResult, setQuantResult] = useState('')
  const [seatsText, setSeatsText] = useState('')
  const [vram, setVram] = useState('')
  const [waitReady, setWaitReady] = useState('30')
  const [seatPlan, setSeatPlan] = useState('')
  const [stopName, setStopName] = useState('')
  const [teachProfile, setTeachProfile] = useState('')
  const [distillName, setDistillName] = useState('distill-build')
  const [distillScope, setDistillScope] = useState('all')
  const [distillMax, setDistillMax] = useState('300')
  const [distillPacks, setDistillPacks] = useState('')
  const [distillSkills, setDistillSkills] = useState('')
  const [distillOut, setDistillOut] = useState('')

  function load() {
    setErr('')
    rest('/tiny-status').then(setStatus).catch(e => setErr(errText(e)))
  }
  useEffect(() => {
    load()
    const t = setInterval(load, 45000)
    return () => clearInterval(t)
  }, [])

  function run(label, path, opts) {
    setBusy(label); setMsg(''); setErr('')
    return rest(path, opts).then(d => {
      setOut(d.text || d.error || JSON.stringify(d))
      setMsg((d.ok ? label + ' ok' : label + ' failed') + (d.out ? ' — ' + d.out : ''))
      if (label === 'verify' && d.report) setOut(d.error || JSON.stringify(d.report, null, 2))
      load()
      return d
    }).catch(e => setErr(errText(e))).finally(() => setBusy(''))
  }

  function parseSeats() {
    return seatsText.split(/[\n,]+/).map(s => s.trim()).filter(Boolean)
  }

  function buildCompound() {
    const packs = compoundPacks.split(',').map(s => s.trim()).filter(Boolean)
    if (!compoundName.trim() || packs.length < 2) { setErr('Compound needs a name and at least two comma-separated pack ids.'); return }
    run('Build compound', '/tiny-compound', { method: 'POST', body: { name: compoundName.trim(), packs, force: compoundForce } })
  }

  function quant() {
    if (!quantPack.trim()) { setErr('Choose a pack id for quant estimate.'); return }
    setBusy('quant'); setErr('')
    rest('/tiny/quant-estimate?pack=' + encodeURIComponent(quantPack.trim()) + '&bits=' + encodeURIComponent(quantBits))
      .then(d => setQuantResult(d.ok ? JSON.stringify(d.estimate, null, 2) : (d.error || 'estimator failed')))
      .catch(e => setErr(errText(e))).finally(() => setBusy(''))
  }

  function seatAction(which) {
    const seats = parseSeats()
    if (!seats.length) { setErr('Add at least one seat: NAME=MODEL[:PORT]'); return }
    const body = { seats }
    if (vram.trim()) body.vram_mb = parseInt(vram, 10)
    if (which === 'start' && waitReady.trim()) body.wait_ready = parseInt(waitReady, 10)
    setBusy(which); setErr(''); setMsg('')
    rest('/tiny/seats/' + which, { method: 'POST', body }).then(d => {
      const text = d.text || d.error || JSON.stringify(d)
      if (which === 'plan') setSeatPlan(text)
      setOut(text)
      setMsg(d.ok ? 'Seats ' + which + ' ok' : 'Seats ' + which + ' failed')
      load()
    }).catch(e => setErr(errText(e))).finally(() => setBusy(''))
  }

  function stopSeats() {
    const body = {}
    if (stopName.trim()) body.name = stopName.trim()
    run('Stop seats', '/tiny/seats/stop', { method: 'POST', body })
  }

  function distill() {
    const body = { name: distillName.trim() || 'distill-build', scope: distillScope }
    if (distillMax.trim()) body.max_conversations = parseInt(distillMax, 10)
    if (distillPacks.trim()) body.packs = distillPacks.trim()
    if (distillSkills.trim()) body.skills = distillSkills.trim()
    setBusy('distill'); setErr(''); setMsg('')
    rest('/tiny/distill', { method: 'POST', body }).then(d => {
      setDistillOut(d.out || '')
      setOut(d.text || d.error || '')
      setMsg(d.ok ? 'Distill build ok' : 'Distill build failed')
    }).catch(e => setErr(errText(e))).finally(() => setBusy(''))
  }

  const packs = status && Array.isArray(status.packs) ? status.packs : []
  const compounds = status && Array.isArray(status.compounds) ? status.compounds : []
  const seats = status && Array.isArray(status.seats) ? status.seats : []

  return h('div', { className: 'flex flex-col gap-3' },
    err ? h(Msg, { text: err, ok: false }) : null,
    msg ? h(Msg, { text: msg, ok: !/failed/i.test(msg) }) : null,
    h(Panel, { title: 'LittleBit overview' },
      h('div', { className: 'flex flex-wrap gap-2' },
        h(Btn, { onClick: load, children: 'Refresh' }),
        h(Btn, { onClick: () => run('verify', '/tiny/verify', {}), disabled: busy === 'verify', children: busy === 'verify' ? 'Verifying…' : 'Verify packs' }),
        h(Btn, { onClick: () => run('packs', '/tiny/packs', {}), disabled: busy === 'packs', children: 'List packs' })
      ),
      status ? h('div', { className: 'flex flex-wrap gap-4' },
        h('div', null, 'Packs: ', h('b', null, status.packs_count || packs.length)),
        h('div', null, 'Compounds: ', h('b', null, compounds.length)),
        h('div', null, 'Seats: ', h('b', null, (status.seats_up || 0) + '/' + (status.seats_count || seats.length) + ' up')),
        h('div', null, 'State: ', h('b', null, status.ok ? 'ok' : 'errors'))
      ) : h('div', { className: MUTED }, 'Loading LittleBit status…'),
      status && status.errors && status.errors.length ? h('div', { className: 'text-xs text-red-300' }, status.errors.join(' · ')) : null
    ),
    h(Panel, { title: 'Packs' },
      packs.length ? packs.map(p => h('div', { key: p.pack_id || p.name, className: 'flex flex-wrap justify-between gap-2 border-b border-(--ui-stroke-secondary) pb-1' },
        h('span', null, h('b', null, p.pack_id), ' — ', p.name || ''),
        h('span', { className: MUTED }, (p.skill_count || 0) + ' skills · ' + (p.example_count || 0) + ' examples')
      )) : h('div', { className: MUTED }, 'No packs listed yet.'),
      h('div', { className: 'flex flex-wrap gap-2 items-end' },
        h('div', { className: 'flex flex-col gap-1 flex-1 min-w-[180px]' },
          h('label', { className: MUTED }, 'Teach: build a pack from a Hermes profile'),
          h('input', { value: teachProfile, onChange: e => setTeachProfile(e.target.value), placeholder: 'profile name (e.g. web-builder)', className: INPUT })
        ),
        h(Btn, {
          onClick: () => {
            if (!teachProfile.trim()) { setErr('Enter a profile name to teach.'); return }
            run('Teach profile', '/tiny/teach', { method: 'POST', body: { profile: teachProfile.trim() } })
          },
          disabled: busy === 'Teach profile',
          children: busy === 'Teach profile' ? 'Building pack…' : 'Teach packs from profile'
        })
      )
    ),
    h(Panel, { title: 'Compound packs' },
      compounds.length ? compounds.map(c => h('div', { key: c.pack_id, className: 'flex flex-wrap justify-between gap-2 border-b border-(--ui-stroke-secondary) pb-1' },
        h('span', null, h('b', null, c.pack_id), ' — ', c.name || '', ' ← ', (c.sources || []).join(', ')),
        h('span', { className: MUTED }, (c.skill_count || 0) + ' skills · ' + (c.example_count || 0) + ' examples · ' + (c.review_status || 'unknown'))
      )) : h('div', { className: MUTED }, 'No compound packs yet.'),
      h('div', { className: 'flex flex-wrap gap-2 items-end' },
        h('div', { className: 'flex flex-col gap-1 flex-1 min-w-[140px]' },
          h('label', { className: MUTED }, 'Compound name'),
          h('input', { value: compoundName, onChange: e => setCompoundName(e.target.value), placeholder: 'e.g. builder-mix', className: INPUT })
        ),
        h('div', { className: 'flex flex-col gap-1 flex-[2] min-w-[180px]' },
          h('label', { className: MUTED }, 'Source packs (comma separated, 2+)'),
          h('input', { value: compoundPacks, onChange: e => setCompoundPacks(e.target.value), placeholder: 'web-builder,repo-engineer', className: INPUT })
        ),
        h('label', { className: 'flex items-center gap-2 text-xs min-h-[40px]' },
          h('input', { type: 'checkbox', checked: compoundForce, onChange: e => setCompoundForce(e.target.checked) }),
          'Force rebuild'
        ),
        h(Btn, { onClick: buildCompound, disabled: busy === 'Build compound', children: busy === 'Build compound' ? 'Building…' : 'Build compound' })
      ),
      h('div', { className: 'flex flex-wrap gap-2 items-end' },
        h('div', { className: 'flex flex-col gap-1 flex-1 min-w-[160px]' },
          h('label', { className: MUTED }, 'Quant estimate pack'),
          h('input', { value: quantPack, onChange: e => setQuantPack(e.target.value), placeholder: 'compound pack id', className: INPUT })
        ),
        h('div', { className: 'flex flex-col gap-1 w-24' },
          h('label', { className: MUTED }, 'Bits'),
          h('select', { value: quantBits, onChange: e => setQuantBits(e.target.value), className: INPUT },
            ['2', '3', '4', '5', '6', '8'].map(b => h('option', { key: b, value: b }, b + '-bit'))
          )
        ),
        h(Btn, { onClick: quant, disabled: busy === 'quant', children: busy === 'quant' ? 'Estimating…' : 'Quant estimate' })
      ),
      quantResult ? h(Pre, { children: quantResult }) : null
    ),
    h(Panel, { title: 'Multi-seat tiny models' },
      seats.length ? seats.map(s => h('div', { key: s.name || s.port, className: 'flex flex-wrap justify-between gap-2 border-b border-(--ui-stroke-secondary) pb-1' },
        h('span', null, h('b', null, s.name), ' — ', s.model || '', ' · :', s.port, ' · ', s.url || ''),
        h(Pill, { ok: !!s.up, children: s.up ? 'up' : (s.status || 'down') })
      )) : h('div', { className: MUTED }, 'No seats recorded.'),
      h('div', { className: 'flex flex-col gap-1' },
        h('label', { className: MUTED }, 'Seats (one per line: NAME=MODEL[:PORT])'),
        h('textarea', {
          rows: 3,
          value: seatsText,
          onChange: e => setSeatsText(e.target.value),
          placeholder: 'tiny=local/model.gguf',
          className: INPUT,
          style: { fontFamily: 'ui-monospace, monospace' }
        })
      ),
      h('div', { className: 'flex flex-wrap gap-2 items-end' },
        h('div', { className: 'flex flex-col gap-1 w-28' },
          h('label', { className: MUTED }, 'VRAM MB (opt)'),
          h('input', { type: 'number', value: vram, onChange: e => setVram(e.target.value), className: INPUT })
        ),
        h('div', { className: 'flex flex-col gap-1 w-28' },
          h('label', { className: MUTED }, 'Wait ready s'),
          h('input', { type: 'number', value: waitReady, onChange: e => setWaitReady(e.target.value), className: INPUT })
        ),
        h(Btn, { onClick: () => seatAction('plan'), disabled: busy === 'plan', children: busy === 'plan' ? 'Planning…' : 'Plan' }),
        h(Btn, { onClick: () => seatAction('start'), disabled: busy === 'start', children: busy === 'start' ? 'Starting…' : 'Start seats' })
      ),
      h('div', { className: 'flex flex-wrap gap-2 items-end' },
        h('div', { className: 'flex flex-col gap-1 flex-1 min-w-[160px]' },
          h('label', { className: MUTED }, 'Stop one seat (blank = all)'),
          h('input', { value: stopName, onChange: e => setStopName(e.target.value), placeholder: 'seat name', className: INPUT })
        ),
        h(Btn, { onClick: stopSeats, disabled: busy === 'Stop seats', children: busy === 'Stop seats' ? 'Stopping…' : 'Stop' })
      ),
      seatPlan ? h(Pre, { children: seatPlan }) : null
    ),
    h(Panel, { title: 'Distill / dataset build' },
      h('div', { className: 'flex flex-wrap gap-2 items-end' },
        h('div', { className: 'flex flex-col gap-1 w-36' },
          h('label', { className: MUTED }, 'Output name'),
          h('input', { value: distillName, onChange: e => setDistillName(e.target.value), className: INPUT })
        ),
        h('div', { className: 'flex flex-col gap-1 w-28' },
          h('label', { className: MUTED }, 'Scope'),
          h('select', { value: distillScope, onChange: e => setDistillScope(e.target.value), className: INPUT },
            h('option', { value: 'all' }, 'All'),
            h('option', { value: 'parts' }, 'Parts'),
            h('option', { value: 'focused' }, 'Focused')
          )
        ),
        h('div', { className: 'flex flex-col gap-1 w-28' },
          h('label', { className: MUTED }, 'Max convos'),
          h('input', { type: 'number', value: distillMax, onChange: e => setDistillMax(e.target.value), className: INPUT })
        ),
        h('div', { className: 'flex flex-col gap-1 flex-1 min-w-[150px]' },
          h('label', { className: MUTED }, 'Packs (opt, comma)'),
          h('input', { value: distillPacks, onChange: e => setDistillPacks(e.target.value), className: INPUT })
        )
      ),
      h('div', { className: 'flex flex-wrap gap-2 items-end' },
        h('div', { className: 'flex flex-col gap-1 flex-1 min-w-[180px]' },
          h('label', { className: MUTED }, 'Skills (opt, comma)'),
          h('input', { value: distillSkills, onChange: e => setDistillSkills(e.target.value), className: INPUT })
        ),
        h(Btn, { onClick: distill, disabled: busy === 'distill', children: busy === 'distill' ? 'Building dataset…' : 'Build distill dataset' })
      ),
      distillOut ? h('div', { className: MUTED + ' font-mono break-all' }, 'Dataset: ' + distillOut) : null
    ),
    out ? h(Panel, { title: 'Output' }, h(Pre, { children: out })) : null
  )
}

function SubscriptionsTab({ rest }) {
  const [subs, setSubs] = useState(null)
  const [err, setErr] = useState('')
  const [busy, setBusy] = useState(false)

  function load() {
    setBusy(true); setErr('')
    rest('/subscriptions').then(setSubs).catch(e => setErr(errText(e))).finally(() => setBusy(false))
  }
  useEffect(() => { load() }, [])
  const list = subs && Array.isArray(subs.subscriptions) ? subs.subscriptions : []
  return h('div', { className: 'flex flex-col gap-3' },
    h('div', { className: 'flex gap-2' },
      h(Btn, { onClick: load, disabled: busy, children: busy ? 'Loading…' : 'Refresh subscriptions' })
    ),
    err ? h(Msg, { text: err, ok: false }) : null,
    subs && !subs.ok ? h(Msg, { text: subs.error || 'subscriptions failed', ok: false }) : null,
    list.map(s => {
      const authOk = s.auth && (s.auth.present || !s.auth_required)
      return h(Panel, { key: s.id || s.name, title: s.name + (s.vendor ? ' — ' + s.vendor : '') },
        h('div', { className: 'flex flex-wrap gap-2 items-center' },
          h(Pill, { ok: !!s.installed, children: s.installed ? 'installed' : 'not installed' }),
          h(Pill, { ok: !!authOk, children: authOk ? 'auth present' : 'needs login' }),
          s.is_hermes_default ? h(Pill, { ok: true, children: 'Hermes default' }) : null
        ),
        h(Row, { label: 'Provider / model', value: (s.hermes_provider || '—') + ' / ' + (s.default_model || '—') }),
        h(Row, { label: 'Version', value: s.version || '—' }),
        h(Row, { label: 'State', value: s.setup_state || '—' }),
        s.login_cmd ? h('div', { className: MUTED + ' font-mono' }, 'login: ' + s.login_cmd) : null,
        s.note ? h('div', { className: MUTED }, s.note) : null
      )
    }),
    subs && subs.ok && !list.length ? h('div', { className: MUTED }, 'No subscription CLIs discovered.') : null
  )
}

function FreeCouncilTab({ rest }) {
  const [seats, setSeats] = useState(null)
  const [err, setErr] = useState('')
  const [msg, setMsg] = useState('')
  const [busy, setBusy] = useState(false)

  function load() {
    setErr('')
    rest('/free-council/seats').then(setSeats).catch(e => setErr(errText(e)))
  }
  useEffect(() => { load() }, [])

  function daily() {
    setBusy(true); setMsg('')
    rest('/free-council/daily', { method: 'POST', body: {} }).then(d => { setMsg(d.text || d.error || ''); load() }).catch(e => setErr(errText(e))).finally(() => setBusy(false))
  }

  const list = seats && Array.isArray(seats.seats) ? seats.seats : []
  const ready = list.filter(s => s.ready).length
  return h('div', { className: 'flex flex-col gap-3' },
    h('div', { className: 'flex flex-wrap gap-2' },
      h(Btn, { onClick: load, children: 'Refresh seats' }),
      h(Btn, { onClick: daily, disabled: busy, children: busy ? 'Refreshing daily…' : 'Refresh daily' })
    ),
    err ? h(Msg, { text: err, ok: false }) : null,
    msg ? h(Pre, { children: msg }) : null,
    seats && seats.state ? h('div', { className: MUTED }, 'Last refresh: ' + (seats.state.last_refresh || '—') + ' · ready ' + ready + ' of ' + list.length) : null,
    list.map(s => h(Panel, { key: s.provider || s.name, title: s.name || s.provider },
      h('div', { className: 'flex flex-wrap gap-2 items-center' },
        h(Pill, { ok: !!s.ready, children: s.ready ? 'READY' : (s.reason || 'missing key') }),
        s.profile ? h('span', { className: MONO }, 'profile: ' + s.profile) : null,
        s.key_source ? h('span', { className: MUTED }, s.key_source) : null
      ),
      s.models && s.models.length ? h('div', { className: 'text-xs break-words' }, 'models: ' + s.models.join(', ')) : null
    )),
    seats && seats.ok && !list.length ? h('div', { className: MUTED }, 'No seats saved yet — run free-council seats list.') : null
  )
}

const TABS = [
  { id: 'status', label: 'Status' },
  { id: 'knowledge', label: 'Knowledge' },
  { id: 'tokens', label: 'Tokens & usage' },
  { id: 'tiny', label: 'Tiny models' },
  { id: 'subscriptions', label: 'Subscriptions' },
  { id: 'council', label: 'Free council' }
]

function PowerkitPage({ rest }) {
  const [tab, setTab] = useState('status')
  return h('div', { className: WRAP },
    h('div', { className: 'flex flex-col gap-1' },
      h('div', { className: 'text-base font-semibold' }, 'Hermes Powerkit'),
      h('div', { className: MUTED }, 'Stack health, knowledge, token switch, LittleBit tiny models, subscriptions and free council — inside Hermes.')
    ),
    h('div', { className: 'flex flex-wrap gap-2' },
      TABS.map(t => h('button', {
        key: t.id,
        type: 'button',
        onClick: () => setTab(t.id),
        className: BTN + (tab === t.id ? ' font-semibold' : ''),
        style: tab === t.id ? { outline: '2px solid var(--ui-accent)' } : undefined,
        children: t.label
      }))
    ),
    tab === 'status' ? h(StatusTab, { rest }) : null,
    tab === 'knowledge' ? h(KnowledgeTab, { rest }) : null,
    tab === 'tokens' ? h(TokensTab, { rest }) : null,
    tab === 'tiny' ? h(TinyTab, { rest }) : null,
    tab === 'subscriptions' ? h(SubscriptionsTab, { rest }) : null,
    tab === 'council' ? h(FreeCouncilTab, { rest }) : null
  )
}

function PowerkitChip() {
  return h(Tip, { label: 'Powerkit — stack, knowledge, tiny models' },
    h('button', {
      type: 'button',
      className: 'inline-flex h-full items-center gap-1 px-1.5 text-[0.6875rem] transition-colors text-(--ui-text-tertiary) hover:bg-(--chrome-action-hover) hover:text-foreground',
      onClick: () => { haptic('tap'); host.navigate('/powerkit') },
      children: '⚡ Powerkit'
    })
  )
}

export default {
  id: ID,
  name: 'Hermes Powerkit',
  register(ctx) {
    ctx.register({
      id: 'page',
      area: ROUTES_AREA,
      title: 'Powerkit',
      data: { path: '/powerkit' },
      render: () => h(PowerkitPage, { rest: ctx.rest })
    })
    ctx.register({
      id: 'nav',
      area: SIDEBAR_NAV_AREA,
      data: { path: '/powerkit', label: 'Powerkit', codicon: 'zap' }
    })
    ctx.register({
      id: 'chip',
      area: STATUSBAR_AREAS.right,
      order: 5,
      render: () => h(PowerkitChip, {})
    })
    ctx.register({
      id: 'palette',
      area: PALETTE_AREA,
      data: {
        id: 'powerkit.open',
        label: 'Powerkit: Open stack controls',
        keywords: ['powerkit', 'knowledge', 'littlebit', 'packs', 'tiny', 'usage', 'tokens', 'council'],
        run: () => host.navigate('/powerkit')
      }
    })
  }
}
