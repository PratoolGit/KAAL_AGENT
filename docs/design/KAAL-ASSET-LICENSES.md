# KAAL — Asset & Dependency License Register

Updated: 2026-12-25

Every external resource, font reference, icon convention, and design asset used in KAAL's redesigned UI (`rust/apps/web`) is recorded below. No paid templates, commercial kits, or proprietary icon packs were purchased or bundled.

| Asset / Resource | Source URL | License | Bundled or Reference? | Attribution / Compliance Notes |
| --- | --- | --- | --- | --- |
| **KAAL App Emblem** (`kaal-icon.png`, `favicon.png`, `icons/*`) | User-provided (`Futuristic_KAAL_AI_Emblem.png`) | Owned by project owner | Bundled | Generated locally via Python/Pillow into PNG & multi-size ICO assets |
| **React / Vite / TypeScript** | https://github.com/facebook/react · https://github.com/vitejs/vite | MIT | Bundled (existing deps) | Standard license preserved in `package-lock.json` |
| **Lucide Icon Conventions** | https://lucide.dev/ | ISC | Reference / SVG geometry | No external icon package added; clean stroke SVGs authored in `src/icons.tsx` |
| **Inter font family** | https://fonts.google.com/specimen/Inter | SIL OFL 1.1 | System fallback reference | Not bundled as `.woff2` to keep installer lightweight; falls back cleanly to Windows `Segoe UI Variable Text` / `Segoe UI` |
| **JetBrains Mono font family** | https://fonts.google.com/specimen/JetBrains+Mono | SIL OFL 1.1 | System fallback reference | Falls back cleanly to `Cascadia Code` / `ui-monospace` |
| **shadcn/ui** | https://ui.shadcn.com/ | MIT | Reference only | Component API and visual hierarchy patterns studied |
| **Radix UI Primitives & Colors** | https://www.radix-ui.com/ | MIT | Reference only | Accessibility, modal Escape handling, and contrast principles adapted |
| **Tauri v2** | https://tauri.app/ | MIT / Apache-2.0 | Existing runtime | Desktop shell unchanged |
