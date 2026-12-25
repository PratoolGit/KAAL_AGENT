# KAAL — Design References & Research Log

Date: 2026-12-25 · All commercial products and OSS libraries researched live via web search and verified reference specs.

## 1. Professional Product References (8 Inspected)

| Product | Official URL | Key Verified Patterns Adopted |
| --- | --- | --- |
| **Linear** | https://linear.app/ | 4-step near-black/graphite surface ladder carrying hierarchy without heavy shadows, translucent hairlines (`rgba(255,255,255,0.048–0.075)`), single restrained chromatic accent, `cv01/ss03` OpenType features, compact collapsible sidebar (`Ctrl+B`), keyboard-first workflows |
| **Raycast** | https://www.raycast.com/ | Multi-layer **inset specular top highlight** (`inset 0 1px 0 rgba(255,255,255,0.05)`) for native desktop depth, physical `<kbd>` keycaps, command-palette-first flow (`Ctrl+K`), crisp dark-mode legibility |
| **Arc** | https://arc.net/ | Calm grouped desktop navigation (`Core`, `Workspace`, `System`), contextual side drawer (Approvals & Inbox), minimal chrome |
| **Claude** | https://claude.ai/ | Unboxed editorial AI prose (`max-width: 760px`, `line-height: 1.68`), calm user bubbles, quiet hover-reveal message actions, uncluttered composer |
| **Perplexity** | https://www.perplexity.ai/ | Centered Home command composer (`max-width: 720px`) paired with pill suggestion prompts and crisp container vs pill radius contrast |
| **Notion** | https://www.notion.com/ | Two-pane Settings layout (sticky left section nav + focused single-column form), progressive disclosure for Advanced OAuth settings |
| **Cursor** | https://cursor.com/ | Dense developer-oriented panel discipline, monospace technical labels (`JetBrains Mono`), quiet status chips |
| **Vercel** | https://vercel.com/ | Dual-radius scale (`6px` controls / `12px` containers / `9999px` pills), tabular numerals, restrained semantic status dots |

## 2. Free & Open-Source Resources Evaluated (10+)

| Library / Resource | URL | License | Usage in KAAL |
| --- | --- | --- | --- |
| **shadcn/ui** | https://ui.shadcn.com/ | MIT | Dialog, Command, Tabs, Search, Button patterns adapted (zero extra runtime dep) |
| **Radix UI Primitives** | https://www.radix-ui.com/ | MIT | Accessible modal `Escape` handling, `aria-selected`/`aria-pressed` semantics |
| **Radix Colors** | https://www.radix-ui.com/colors | MIT | Dark-mode neutral contrast ladder principles |
| **Lucide Icons** | https://lucide.dev/ | ISC | Unified 24×24 stroke geometry (`strokeWidth: 1.65`) mirrored in `src/icons.tsx` |
| **Mantine UI** | https://ui.mantine.dev/ | MIT | Settings sectioning & form spacing reference |
| **HyperUI** | https://www.hyperui.dev/ | MIT | Toolbar and form layout spacing reference |
| **Aceternity UI** | https://ui.aceternity.com/ | MIT (free blocks) | Restrained focus-ring and orb glow principles |
| **Magic UI** | https://magicui.design/ | MIT | Shimmer skeleton & live pulse indicator patterns |
| **Google Fonts (`Inter`, `JetBrains Mono`)** | https://fonts.google.com/ | SIL OFL 1.1 | System-first font fallback stack (zero heavy bundle bloat) |
| **Figma Community** | https://www.figma.com/community/ | Starter / Community | Token organization & dark SaaS kit patterns inspected via connected Figma file (`uP7A3sQc967zIFlIwnureA`) |

## 3. Stitch & Figma Access Status

- **Google Stitch (`https://stitch.withgoogle.com/`)**: **NOT ACCESSIBLE** in this remote sandbox (no Stitch MCP server or interactive browser sign-in). Not claimed as used.
- **Figma**: **CONNECTED** (`uP7A3sQc967zIFlIwnureA`, Starter tier, 1 variable mode limit). Boards visually inspected via `get_screenshot` earlier in this project.
