# KAAL Nocturne UI Design System

Updated: 2026-12-24

KAAL uses the **Nocturne** design system — a monochrome-first dark interface inspired by Linear, Raycast, Claude, Perplexity, Vercel, and JARVIS, engineered for low resource overhead on desktop hardware.

## Core Tokens (`rust/apps/web/src/styles.css`)

| Role | Dark (`#09090b`) | Light (`#ffffff`) |
| --- | --- | --- |
| Canvas (`--bg`) | `#09090b` | `#ffffff` |
| Sidebar Rail (`--rail`) | `#0c0c0f` | `#f7f7f9` |
| Surface (`--surface`) | `#111115` | `#fafafa` |
| Elevated (`--surface-elevated`) | `#17171c` | `#f3f4f6` |
| Hairline (`--line`) | `rgba(255,255,255,0.07)` | `rgba(9,9,11,0.09)` |
| Primary CTA (`--cta-bg` / `--cta-ink`) | `#fafafa` / `#09090b` | `#09090b` / `#fafafa` |
| Presence Accent (`--accent` / `--cyan`) | `#7c8cff` / `#38bdf8` | `#4f46e5` / `#0284c7` |

Optional subtle orb accent palettes are selectable in **Settings → Appearance** and the Command Palette: **Nocturne** (periwinkle/sky), **Nocturne Sky** (sky/teal), and **Nocturne Warm** (amber/carbon).

## Keyboard Shortcuts

- `Ctrl+K` / `⌘K` — Open Command Palette (navigation, actions, themes, approvals).
- `Ctrl+B` / `⌘B` — Collapse or expand the navigation sidebar (persisted in `localStorage`).
- `Esc` — Dismiss dialogs, Command Palette, or Notifications drawer.
- `Enter` / `Shift+Enter` — Send or insert newline in Home command input and Chat composer.

## Key Components

- `components/KaalOrb.tsx` — Lightweight GPU-composited harmonic SVG presence orb reacting to `idle`, `listening`, `thinking`, `speaking`, and `error` phases plus microphone RMS `level`.
- `components/Markdown.tsx` — Zero-dependency XSS-safe Markdown renderer (headings, lists, blockquotes, tables, fenced code blocks with Copy button, safe URL allowlist).
- `components/CommandPalette.tsx` — Global `Ctrl+K` keyboard-navigable command center.
- `components/Wizard.tsx` — 4-step non-technical onboarding (Welcome → Provider Cards → Voice & Privacy → Autonomy).
- `components/ui.tsx` — Shared primitives (`Panel`, `Badge`, `Stat`, `Skeleton`, `SkeletonRows`, `Modal`, `Field`, `Toggle`, `Empty`, `ErrorBoundary`).
- `icons.tsx` — Crisp Lucide-style 24×24 stroke icons with zero runtime bundle dependency.

## Signature Layouts

- **Home (`views/Home.tsx`)** — Centered `<KaalOrb />`, time-aware greeting, working Raycast/Perplexity-style command composer (launches and auto-sends into Chat), quick prompt pills, inline approval bar, and flat 3-column hairline workspace summary with skeleton loading.
- **Chat (`views/Chat.tsx`)** — Unboxed centered `760px` editorial prose column for assistant replies, right-aligned user prompt pill, collapsible reasoning disclosure, tool execution pills, inline Approve/Deny cards, conversation search, Markdown export, read-aloud, and retry.
- **Live Talk (`views/Live.tsx`)** — Full `<KaalOrb size={184} />` voice stage with 40-bar audio-reactive waveform, Push-to-Talk / Live Talk modes, barge-in, and transcript panel.
