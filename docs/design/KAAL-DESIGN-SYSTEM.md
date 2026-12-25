# KAAL — Nocturne / Graphite Design System

Updated: 2026-12-25 · Source of truth: `rust/apps/web/src/styles.css` & `rust/apps/web/src/theme.ts`

## 1. Philosophy

**KAAL — Premium Dark Intelligence Workspace.** Graphite surfaces, razor hairlines, Linear's density and restraint, Raycast's specular inset depth and keycaps, Claude's editorial prose, and KAAL's emblem-harmonized violet→cyan `KaalOrb`.

## 2. Color Tokens (Dark Default)

| Token | Value | Purpose |
| --- | --- | --- |
| `--bg` | `#101114` | Main application canvas |
| `--rail` | `#13151b` | Sidebar & code block surface |
| `--surface` | `#171920` | Panels, composers, stat strip |
| `--surface-elevated` | `#1e212a` | Active nav, user bubbles, secondary buttons, modals |
| `--surface-hover` | `#252936` | Hover state |
| `--text-strong` | `#f2f3f5` | Headings & primary labels |
| `--text` | `#d7dbe3` | Body & prose copy |
| `--muted` | `#989fae` | Secondary labels & inactive nav |
| `--dim` | `#6e7584` | Metadata, placeholders, timestamps |
| `--accent` | `#4f8cff` | Electric blue focus rings, active selection wash, indicators |
| `--violet` | `#9b72ff` | Controlled emblem-harmonized highlight |
| `--line` / `--line-subtle` / `--line-strong` | `rgba(255,255,255, 0.075 / 0.048 / 0.13)` | Hairlines & interactive outlines |

Optional `quartz` / `copper` accents and full **Light Mode** (`data-mode="light"`) share the same CSS custom properties.

## 3. Typography & OpenType

- **Sans**: `'Inter', 'Segoe UI Variable Text', 'Segoe UI', system-ui, -apple-system, sans-serif`
- **Features**: `font-feature-settings: 'cv01' 1, 'cv02' 1, 'cv03' 1, 'cv04' 1, 'ss03' 1;`
- **Mono**: `'JetBrains Mono', 'Cascadia Code', ui-monospace, monospace`
- **Scale**: Home greeting `27px / 560 / -0.028em`, assistant prose `14px / 1.68 / max 760px`, body `13px`, controls `12px`, section headers `10px / uppercase / 0.08em`.

## 4. Radius, Elevation & Motion

- **Dual-radius**: `6px` buttons/inputs/nav, `8px` cards/menus, `10px` panels, `14px` composers/modals, `999px` badges/pills.
- **Specular inset**: `--inset-hi: inset 0 1px 0 rgba(255,255,255,0.05)` on panels, icon tiles, composers, and modals.
- **Motion**: `--ease: cubic-bezier(0.22, 0.68, 0.16, 1)`, `--fast: 130ms`, `--normal: 200ms`. Respects `prefers-reduced-motion: reduce`.

## 5. Key Reusable Components (`rust/apps/web/src/components/ui.tsx`)

`Panel`, `Badge`, `Stat`, `Skeleton`, `SkeletonRows`, `Empty`, `Spinner`, `SearchInput`, `humanizeStatus`, `Modal`, `Field`, `Toggle`, `ErrorBoundary`, `CommandPalette`, `KaalOrb`, `Markdown`, `Wizard`.
