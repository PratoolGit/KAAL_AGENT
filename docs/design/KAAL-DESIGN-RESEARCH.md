# KAAL — Design Research & Reference Analysis

Updated: 2026-12-25 · Active stack: `rust/apps/web` (React + Vite + TypeScript + Tauri desktop shell)

## 1. Professional Product References

Eight commercial products were analyzed for interaction patterns, visual hierarchy, density, and desktop ergonomics. No product was cloned; specific principles were adapted into an original KAAL identity anchored to the futuristic KAAL emblem (`Futuristic_KAAL_AI_Emblem.png`).

| Product | Official URL | Design Problem Solved | Patterns Adopted for KAAL |
| --- | --- | --- | --- |
| **Linear** | https://linear.app/ | Dense multi-view desktop productivity without visual clutter | Compact collapsible sidebar (`Ctrl+B` / `⌘B`), hairline borders (`rgba(255,255,255,0.07)`), monochrome primary CTAs, restrained status color, keyboard-first workflows |
| **Raycast** | https://www.raycast.com/ | Fast command execution from anywhere in the desktop app | Central command composer on Home, `Ctrl+K` / `⌘K` Command Palette, subtle shortcut chips (`kbd`), immediate action feedback |
| **Arc** | https://arc.net/ | Calm, native-feeling desktop navigation | Grouped sidebar sections (`Core`, `Workspace`, `System`), contextual side drawers (Approvals & Notifications), minimal chrome |
| **Notion** | https://www.notion.com/ | Approachable hierarchy and clean settings/workspace forms | Clear grouped settings panels, progressive disclosure (`<details>` for Advanced/Developer OAuth), honest empty states |
| **Perplexity** | https://www.perplexity.ai/ | AI answer readability and research-oriented composition | Centered prompt box on Home with suggested prompt pills, structured editorial response layout with clean metadata row |
| **Claude** | https://claude.ai/ | Long-form conversational comfort and prose readability | Unboxed 760px max-width assistant prose, generous line-height (`1.68`), calm user bubbles, subtle collapsible reasoning disclosure |
| **Superhuman** | https://superhuman.com/ | Speed and confidence during repeated actions | Consistent fast transitions (`130ms` hover / `200ms` layout), single-key modal dismissal (`Escape`), crisp inline confirmation states |
| **Vercel** | https://vercel.com/ | High-contrast dark surfaces and technical clarity | Deep graphite/obsidian canvas, tabular numerals for metrics/timestamps, clean status badges (`green`/`amber`/`red`/`cyan`/`violet`) |

## 2. Free & Open-Source UI Libraries Evaluated

| Resource | Official URL | Purpose / Patterns Studied | Free? | License | Compatible with KAAL? | Adopted? |
| --- | --- | --- | --- | --- | --- | --- |
| **shadcn/ui** | https://ui.shadcn.com/ | Open-code Dialog, Command, Tabs, Select, Button patterns | Yes | MIT | Pattern-compatible (no Tailwind in `rust/apps/web`) | Patterns adapted in `ui.tsx` & `CommandPalette.tsx` |
| **Radix UI Primitives** | https://www.radix-ui.com/ | Accessible focus management, Escape-key dismissal, modal semantics | Yes | MIT | Yes (React 18/19) | Behavioral patterns adopted; kept zero-extra-dep |
| **Radix Colors** | https://www.radix-ui.com/colors | Perceptually uniform dark/light neutral and semantic scales | Yes | MIT | Yes (CSS custom properties) | Palette contrast principles applied |
| **Lucide Icons** | https://lucide.dev/ | Consistent 24×24 stroke iconography (1.75px stroke, round caps/joins) | Yes | ISC | Yes | Stroke geometry & style mirrored in `icons.tsx` |
| **HyperUI** | https://www.hyperui.dev/ | Clean form, navigation, and application shell layouts | Yes | MIT | Reference only (Tailwind-based) | Layout spacing studied |
| **Mantine UI** | https://mantine.dev/ | Settings layouts, modals, notification patterns | Yes | MIT | Would add heavy bundle vs current CSS | Reference only |
| **Aceternity UI** | https://ui.aceternity.com/ | Subtle micro-interactions & focus glows (free blocks only) | Free tier | MIT (selected free blocks) | Reference only | Restrained focus ring & orb aura inspired |
| **Magic UI** | https://magicui.design/ | Animated presence indicators and subtle shimmer skeletons | Free tier | MIT | Reference only | Skeleton shimmer & pulse-dot implemented in CSS |
| **Tailwind CSS** | https://tailwindcss.com/ | Design token naming conventions (zinc/slate/neutral rhythm) | Yes | MIT | Not installed in `rust/apps/web` | Token scale adapted in `styles.css` |
| **Heroicons** | https://heroicons.com/ | Minimal outline UI icon proportions | Yes | MIT | Reference only | Cross-checked against Lucide proportions |
| **Google Fonts (Inter / JetBrains Mono)** | https://fonts.google.com/ | Clean UI sans + legible coding monospace fallback | Yes | SIL OFL 1.1 | Yes (system fallback chain used offline) | System-first font stack with `Inter` & `JetBrains Mono` |

## 3. Google Stitch & Figma Community Status

- **Google Stitch (`https://stitch.withgoogle.com/`)**: **NOT CONNECTED / NOT ACCESSIBLE** in this remote environment (no Stitch MCP server or interactive authenticated browser login is available). No claims are made that Stitch generated these screens.
- **Figma (`https://www.figma.com/community/`)**: **CONNECTED** via Figma MCP. Working design file created on Starter tier (`uP7A3sQc967zIFlIwnureA`):
  - Token collections: `KAAL Primitives`, `KAAL Color` (1-mode Starter plan limit with dark & light tokens side-by-side), `KAAL Layout`.
  - Page 1 (`01 · Design Concepts`): Initial 3 explorations (`Obsidian Atelier`, `Quartz Minimal`, `Copper Studio`) — **rejected** after user review ("all the three are waste very bad").
  - Page 2 (`02 · Nocturne Redesign (v2)`): Refined `Home Command Center`, `Editorial AI Chat`, and `Live Voice` frames, subsequently harmonized with the user-uploaded futuristic KAAL emblem.

## 4. Rejected Directions & Why

1. **Initial 3 Figma Concepts (`Obsidian Atelier` / `Quartz Minimal` / `Copper Studio` as standalone heavy-card dashboards)**: Rejected because boxed KPI cards, excess borders, and generic SaaS layout patterns lacked distinctive desktop AI assistant presence.
2. **Heavy glassmorphism / neon glow on every surface**: Rejected to keep readability sharp, avoid GPU overhead on low-resource Windows PCs, and ensure the KAAL emblem and `KaalOrb` remain the focal points.
3. **Inline OAuth Client ID / Client Secret fields in default consumer screens**: Rejected as unacceptable UX for non-technical users; moved behind collapsed **Advanced / Developer** disclosures.
