# Development

## Requirements

- Rust stable (see `rust-toolchain.toml`)
- Node.js 22+ and npm
- Windows: WebView2, MSVC build tools, NSIS/WiX for installers
- Linux: `libwebkit2gtk-4.1-dev`, `libgtk-3-dev`, `librsvg2-dev` for the Tauri shell

## First build order

The Tauri crate embeds the built frontend at compile time, so build the web bundle
before compiling the workspace from a fresh clone:

```bash
cd apps/web && npm install && npm run build && cd ../..
cargo test --workspace
```

## Commands

```bash
cargo fmt --all --check
cargo clippy --workspace --all-targets
cargo test --workspace
cargo run -p kaal-api            # core only, serves apps/web/dist
cargo run -p kaal-desktop        # native window

cd apps/web && npm install && npm run test && npx tsc --noEmit && npm run build
```

## Mock provider

`tools/mock-provider.py` is a deterministic OpenAI-compatible server for QA without keys:

```bash
python3 tools/mock-provider.py &
# Settings → Add provider → OpenAI-compatible → http://127.0.0.1:18080/v1
```

## Conventions

- fmt and clippy must be clean; warnings are defects.
- New behavior needs a test. Provider and connector tests use `kaal_ai::testing` mocks.
- Never log secrets; use `SecretString` and the vault.
- Keep the UI honest: a control performs its action or is visibly disabled with a reason.
