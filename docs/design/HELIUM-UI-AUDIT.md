# KAAL — Helium UI Audit (Baseline & Fixes)

Date: 2026-12-25 · Active frontend: `rust/apps/web` · Baseline captured via headless Chrome + Playwright at `1366×768`, `1440×900`, `1920×1080`.

## Specific UI Weaknesses Identified (18 Items)

| # | Severity | Area / File | Problem Observed | Resolution Applied |
| --- | --- | --- | --- | --- |
| 1 | High | All secondary panels (`styles.css`) | **Box-in-box soup**: `.list-row` had 4-sided borders and darker `--bg` background inside lighter `.panel` cards | Edge-to-edge hairline rows (`border-bottom: 1px solid var(--line-subtle)`, transparent background) inside `.panel` |
| 2 | High | `Tasks.tsx`, `Activity.tsx` | Bright solid-white `btn primary` pills used for filter tabs competed with real primary CTAs (`Approve`) | Replaced with calm `.segmented` tab controls |
| 3 | High | `Tasks.tsx` | Heavy inline `borderColor: var(--violet)` around selected task row | Replaced with reusable `.list-row.selected` quiet electric-blue wash + 2px left indicator |
| 4 | High | `Memory.tsx` | Five giant empty KPI boxes consumed ~110px vertical height for single digits; invalid `primary` class + inline purple border | Replaced with unified horizontal hairline `.stat-strip` with subtle active underline |
| 5 | High | `Settings.tsx` | Wall of stacked 2-column panels with no section navigation | Refactored into Notion/Linear 2-pane `.settings-shell` (sticky left nav + focused right column) |
| 6 | Medium | `Chat.tsx` | Loud solid-white `New chat` button and purple-bordered thread cards in sidebar rail | Secondary `New chat` button + borderless `.chat-rail .list-row` items with hover-reveal delete |
| 7 | Medium | `Live.tsx` | `.orb-stage` left dead vertical gap underneath relative to right column; nested dark boxes around turns | Full-height stretched `.orb-stage`, honest calm idle meter, flat hairline transcript turns |
| 8 | Medium | `Live.tsx` | Hardcoded inline error styling (`rgba(248,113,113,.4); color: #fca5a5`) | Semantic `.banner.error` token class |
| 9 | Medium | `Memory.tsx` | Gear (`settings`) icon reused for "Edit memory" action | Added crisp pencil `edit` icon in `icons.tsx` and wired it |
| 10 | Medium | `Memory.tsx` | Unstyled native `<input type="range">` on importance slider | Applied `className="slider"` |
| 11 | Medium | `Mcp.tsx` | Unstyled raw `<input type="checkbox">` in Add server modal & bare hint text for empty MCP tools | Replaced with reusable `Toggle` and proper `Empty` state |
| 12 | Medium | `Agents.tsx` | Autonomy level and permission decision rows used raw button clusters | Upgraded to `.segmented` controls showing active state clearly |
| 13 | Medium | `Tasks.tsx`, `Activity.tsx`, `Integrations.tsx`, `Memory.tsx` | Inconsistent search boxes (some bare, one with hand-positioned icon, no clear buttons) | Added reusable `SearchInput` component in `ui.tsx` with icon + clear button |
| 14 | Medium | `Tasks.tsx` | Raw snake_case badge text (`awaiting_approval`) | Added `humanizeStatus()` helper in `ui.tsx` |
| 15 | Medium | `App.tsx` | Overcrowded topbar (dead hidden `activeModel` span + always-shown `Setup` button + clipped notification badge) | Removed dead span, show `Setup` CTA only when unconfigured, nested bell badge cleanly with `box-shadow` cutout, added clean `Online` indicator |
| 16 | Low | `styles.css` | Flat `<kbd>` shortcut boxes with no tactile desktop depth | Physical Raycast-inspired keycap gradient + `border-bottom-width: 2px` |
| 17 | Low | `styles.css` | Hardcoded `rgba(124,140,255,0.25)` in `.banner.info` and heavy black void canvas (`#07080d`) | Migrated to calibrated graphite ladder (`#101114` → `#13151b` → `#171920` → `#1e212a`) with `var(--accent-line)` + OpenType `cv01-04, ss03` |
| 18 | Low | `CommandPalette.tsx` | Arrow-key selection did not scroll hidden options into view | Added `listRef` + `scrollIntoView({ block: 'nearest' })` |
