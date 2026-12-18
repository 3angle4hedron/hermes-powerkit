/**
 * Hermes Sidebar — native desktop plugin: a left-sidebar nav row for every
 * Hermes screen (built-in desktop views + installed plugin pages), grouped
 * Workspace / Tools / System.
 *
 * Uses the real `@hermes/plugin-sdk` SIDEBAR_NAV_AREA contribution (flat rows,
 * `{codicon, label, path}` — see apps/desktop/src/app/routes.ts:148-159). The
 * app renders those rows below its built-in nav rows.
 *
 * Non-destructive: only ADDS `sidebar.nav` rows. Any item the backend marks
 * `native_nav: true` (core sidebar rows: capabilities/messaging/inbox/
 * artifacts/cron, and plugins that ship their own sidebar.nav row) is skipped,
 * and paths are de-duplicated, so nothing already on the sidebar doubles up.
 *
 * Items come from GET /api/plugins/sidebar/items (ctx.rest('/items')). Before
 * that answers — or if the backend half is off — the built-in fallback below
 * still adds the desktop views the core sidebar omits.
 */

import { SIDEBAR_NAV_AREA } from '@hermes/plugin-sdk'

const ID = 'sidebar'
const REFRESH_MS = 60_000

// Desktop views missing from the core sidebar rows (nav-items.tsx ships only
// new-session + capabilities/messaging/inbox/artifacts/cron). Paths match
// apps/desktop/src/app/routes.ts:20-34.
const FALLBACK = [
  { id: 'chats', label: 'Chats', path: '/', codicon: 'comment-discussion', group: 'workspace' },
  { id: 'agents', label: 'Agents', path: '/agents', codicon: 'robot', group: 'workspace' },
  { id: 'connections', label: 'Connections', path: '/connections', codicon: 'plug', group: 'workspace' },
  { id: 'command-center', label: 'Command center', path: '/command-center', codicon: 'dashboard', group: 'tools' },
  { id: 'webhooks', label: 'Webhooks', path: '/webhooks', codicon: 'broadcast', group: 'tools' },
  { id: 'starmap', label: 'Starmap', path: '/starmap', codicon: 'star-full', group: 'tools' },
  { id: 'session-import', label: 'Session import', path: '/session-import', codicon: 'cloud-download', group: 'tools' },
  { id: 'profiles', label: 'Profiles', path: '/profiles', codicon: 'account', group: 'system' },
  { id: 'settings', label: 'Settings', path: '/settings', codicon: 'gear', group: 'system' },
  { id: 'design-system', label: 'Design system', path: '/design-system', codicon: 'symbol-color', group: 'system' }
]

const GROUP_RANK = { workspace: 0, tools: 1, system: 2 }

const slug = value =>
  String(value || '')
    .replace(/[^a-zA-Z0-9]+/g, '-')
    .replace(/^-+|-+$/g, '') || 'item'

/** Rows to contribute: drop native/duplicate/invalid paths, order by group band then server order. */
export function normalise(items) {
  const seen = new Set()
  const rows = []
  for (const raw of Array.isArray(items) ? items : []) {
    if (!raw || typeof raw.path !== 'string' || !raw.path.startsWith('/') || !raw.label) continue
    if (raw.native_nav === true) continue // already on the sidebar natively — never duplicate a path
    if (seen.has(raw.path)) continue
    seen.add(raw.path)
    rows.push(raw)
  }
  return rows
    .map((item, index) => ({ item, index }))
    .sort((a, b) => {
      const ga = GROUP_RANK[a.item.group] ?? GROUP_RANK.tools
      const gb = GROUP_RANK[b.item.group] ?? GROUP_RANK.tools
      const oa = Number.isFinite(Number(a.item.order)) ? Number(a.item.order) : 0
      const ob = Number.isFinite(Number(b.item.order)) ? Number(b.item.order) : 0
      return ga - gb || oa - ob || a.index - b.index
    })
    .map(({ item }, index) => ({ ...item, order: index * 10 }))
}

export default {
  id: ID,
  name: 'Sidebar',
  description: 'Every Hermes screen in the left sidebar — built-in views and installed plugin pages, grouped Workspace / Tools / System.',
  register(ctx) {
    let dispose = null
    let signature = ''

    const apply = items => {
      const rows = normalise(items)
      const next = JSON.stringify(rows)
      if (next === signature) return
      signature = next
      if (dispose) dispose()
      dispose = ctx.registerMany(
        rows.map((row, index) => ({
          id: `nav-${index}-${slug(row.path)}`,
          area: SIDEBAR_NAV_AREA,
          order: row.order,
          data: {
            codicon: row.codicon || 'plug',
            label: row.label,
            path: row.path,
            group: row.group,
            category: row.category,
            panel: row.panel === 'right' ? 'right' : undefined,
            badge: row.badge
          }
        }))
      )
    }

    ctx.onDispose(() => {
      if (dispose) dispose()
      dispose = null
      signature = ''
    })

    const refresh = rescan => {
      let request
      try {
        // POST /refresh rescans installed plugins immediately; the interval poll
        // uses GET /items (cached on the backend, keyed on the plugin folders).
        request = rescan ? ctx.rest('/refresh', { method: 'POST' }) : ctx.rest('/items')
      } catch (error) {
        console.warn('[sidebar] /items failed — keeping the built-in fallback', error)
        return
      }
      if (!request || typeof request.then !== 'function') return
      request
        .then(res => {
          if (res && Array.isArray(res.items) && res.items.length) apply(res.items)
        })
        .catch(error => {
          if (rescan) {
            refresh() // backend without POST /refresh — fall back to the cached GET
            return
          }
          console.warn('[sidebar] /items unavailable — keeping the built-in fallback', error)
        })
    }

    apply(FALLBACK)
    refresh(true)
    if (typeof ctx.setInterval === 'function') ctx.setInterval(() => refresh(), REFRESH_MS)
  }
}
