# KAAL — Nocturne Design System

Updated: 2026-12-25 · Source of truth: `rust/apps/web/src/styles.css` & `rust/apps/web/src/theme.ts`

## 1. Design Philosophy

**Premium Dark Intelligence Workspace** — calm obsidian/graphite surfaces, razor hairlines, monochrome primary actions, and restrained **emblem-derived accents** (electric violet `#A855F7` → cyan `#00D4FF`) reserved strictly for KAAL's presence (`KaalOrb`, active sidebar indicator, focus rings, speaking/streaming states).

## 2. Color Tokens

### Dark Mode (Default — harmonized with `kaal-icon.png`)

| Token | Value | Usage |
| --- | --- | --- |
| `--bg` | `#07080d` | Main application canvas |
| `--rail` | `#0a0b11` | Collapsible sidebar & code block background |
| `--surface` | `#10121a` | Primary panels & command box |
| `--surface-elevated` | `#161923` | Active nav items, user bubbles, secondary buttons |
| `--surface-hover` | `#1d212e` | Hover states |
| `--line` | `rgba(255, 255, 255, 0.07)` | Standard hairline border |
| `--line-subtle` | `rgba(255, 255, 255, 0.045)` | Dividers & rail edge |
| `--line-strong` | `rgba(255, 255, 255, 0.13)` | Interactive input/button borders |
| `--text-strong` | `#fafafa` | Headings, active labels, strong contrast |
| `--text` | `#e4e4e7` | Body copy & assistant prose |
| `--muted` | `#a1a1aa` | Secondary labels & inactive nav |
| `--dim` | `#71717a` | Metadata, timestamps, placeholders |
| `--cta-bg` / `--cta-ink` | `#fafafa` / `#07080d` | Monochrome primary button |
| `--accent` / `--violet` | `#a855f7` / `#b26ff8` | KAAL presence accent, active rail bar, focus ring |
| `--cyan` | `#22d3ee` | Live audio, info banners, secondary orb gradient |
| `--green` | `#34d399` | Verified connected, healthy, speaking |
| `--amber` | `#f59e0b` | Pending approval, paused, warning |
| `--red` | `#f87171` | Destructive actions, errors, stop recording |

Optional accent palettes (`data-theme="quartz"`, `data-theme="copper"`) and complete **Light Mode** (`data-mode="light"`) share the exact same token contract.

## 3. Typography

- **UI Sans**: `'Inter', 'Segoe UI Variable Text', 'Segoe UI', system-ui, -apple-system, sans-serif`
- **Monospace**: `'JetBrains Mono', 'Cascadia Code', ui-monospace, monospace`
- **Scale**:
  - Home greeting: `28px` / `600` / `-0.035em`
  - Topbar title: `13.5px` / `600`
  - Assistant prose: `14px` / `1.68` line-height / max-width `760px`
  - User message: `13.5px` / `1.55`
  - Default UI body: `13px` / `1.5`
  - Controls & buttons: `12px` (`11.5px` small)
  - Section labels: `10px` uppercase / `0.08em` tracking
  - Tabular numerals (`font-variant-numeric: tabular-nums`) on metrics, badges, and timestamps.

## 4. Spacing, Borders, Radius & Elevation

- **Sidebar width**: `224px` expanded, `60px` collapsed (`Ctrl+B` / `⌘B`).
- **Topbar height**: `50px`.
- **Content padding**: `24px 28px 48px` (flush on Chat).
- **Border radius**: `--radius-xl: 18px`, `--radius-lg: 14px`, `--radius: 12px`, `--radius-sm: 9px`, `--radius-xs: 7px`.
- **Elevation**: Subtle dark shadows (`--shadow-sm`, `--shadow-md`, `--shadow-lg`) only on floating composers, active segments, and modals.

## 5. Iconography & Brand Emblem

- **Brand emblem**: `rust/apps/web/public/kaal-icon.png` (256×256), `favicon.png` (64×64), and full Tauri desktop icon set (`32x32.png`, `128x128.png`, `128x128@2x.png`, `icon.png`, multi-size `icon.ico`).
- **UI icons**: Unified 24×24 stroke SVG set (`rust/apps/web/src/icons.tsx`) following Lucide conventions (`strokeWidth={1.75}`, round caps/joins).

## 6. Motion System

- **Easing**: `--ease: cubic-bezier(0.22, 0.68, 0.16, 1)`
- **Durations**: `--fast: 130ms` (hover/color), `--normal: 200ms` (rail collapse/transitions)
- **GPU-composited only**: `transform` and `opacity` (orb rings, waveform bars, button press `scale(0.985)`).
- **Accessibility**: `@media (prefers-reduced-motion: reduce)` respected.

## 7. Core Reusable Components

- `Panel`, `Badge`, `Empty`, `Field`, `Modal`, `Toggle`, `Spinner`, `Skeleton`, `SkeletonRows`, `ErrorBoundary` (`components/ui.tsx`)
- `KaalOrb` (`components/KaalOrb.tsx`) — reactive `idle` / `listening` / `thinking` / `speaking` / `error` SVG orb
- `Markdown` (`components/Markdown.tsx`) — zero-dependency XSS-safe Markdown + code copy blocks + tables
- `CommandPalette` (`components/CommandPalette.tsx`) — `Ctrl+K` / `⌘K` global jump menu
- `Wizard` (`components/Wizard.tsx`) — 4-step first-run onboarding with emblem hero
