# KAAL — Helium Implementation Report

Date: 2026-12-25 · Active frontend: `rust/apps/web` · Branch: `main`

## 1. Files Changed in Helium Pass

| File | Key Changes |
| --- | --- |
| `rust/apps/web/src/styles.css` | Graphite 4-step surface ladder (`#101114` → `#13151b` → `#171920` → `#1e212a`), restrained electric blue (`#4f8cff`) + controlled violet orb (`#9b72ff`), OpenType `cv01-04, ss03`, inset specular top highlights (`--inset-hi`), physical `<kbd>` keycaps, edge-to-edge hairline panel lists (eliminated box-in-box soup), `.list-row.selected`, `.search-wrap`, `.stat-strip`, `.settings-shell`, semantic `.banner.{error,warn,success}`, borderless `.chat-rail` with hover-reveal delete, balanced full-height `.orb-stage`, flat transcript `.turn` rows, responsive breakpoints |
| `rust/apps/web/src/icons.tsx` | Added `edit` (pencil), `sliders`, `layers`, `terminal`, `globe` Lucide-style stroke icons |
| `rust/apps/web/src/components/ui.tsx` | Added reusable `SearchInput` (icon + clear button) and `humanizeStatus()` helper |
| `rust/apps/web/src/components/CommandPalette.tsx` | Added `scrollIntoView({ block: 'nearest' })` for ArrowUp/ArrowDown keyboard navigation |
| `rust/apps/web/src/App.tsx` | Removed dead hidden `activeModel` span, showed subtitle cleanly, showed `Setup` CTA only when unconfigured, nested bell badge cleanly, quiet `Online` status indicator |
| `rust/apps/web/src/views/Tasks.tsx` | `SearchInput`, `.segmented` status filter bar, `.list-row.selected`, `humanizeStatus()` |
| `rust/apps/web/src/views/Activity.tsx` | `SearchInput`, `.segmented` view tabs |
| `rust/apps/web/src/views/Memory.tsx` | Horizontal hairline `.stat-strip` (replacing 5 giant KPI boxes), `SearchInput`, `edit` pencil icon, `className="slider"` |
| `rust/apps/web/src/views/Mcp.tsx` | Reusable `Toggle` replacing raw checkbox, proper `Empty` state for discovered tools |
| `rust/apps/web/src/views/Agents.tsx` | `.segmented` controls for Autonomy level and per-category permission decisions |
| `rust/apps/web/src/views/Chat.tsx` | Secondary `New chat` button + borderless `.list-row.selected` rail items |
| `rust/apps/web/src/views/Live.tsx` | Replaced inline red style with `.banner.error` |
| `rust/apps/web/src/views/Integrations.tsx` | Upgraded catalog search to `SearchInput` |
| `rust/apps/web/src/views/Settings.tsx` | Refactored into 2-pane `.settings-shell` (sticky left nav: Appearance, AI providers, Routing & Sync, Voice, Updates & About + focused right panel) |

## 2. Dependencies & Architecture

- **Zero new npm runtime dependencies added.**
- **Rust backend (`rust/crates/*`, `rust/apps/api`), Tauri shell (`rust/apps/desktop`), and voice/OAuth pipelines completely preserved.**
