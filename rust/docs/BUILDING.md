# Building

## Frontend

```bash
cd apps/web && npm install && npm run build   # emits apps/web/dist
```

## Core

```bash
cargo build --release -p kaal-api
```

## Desktop (Windows)

```powershell
cd apps\web; npm install; npm run build; cd ../..
cargo build --release -p kaal-desktop
cargo install tauri-cli --version "^2" --locked
cd apps/desktop/src-tauri
cargo tauri build --bundles nsis
cargo tauri build --bundles msi
```

Artifacts: `target/release/bundle/nsis/KAAL_0.1.0_x64-setup.exe`,
`target/release/bundle/msi/KAAL_0.1.0_x64_en-US.msi`.

## Portable

Ship `kaal-desktop.exe` (plus a short README). Data stays in the user app-data folder
unless `KAAL_DATA_DIR` points beside the executable.

## WebView2

The NSIS installer runs the evergreen bootstrapper when WebView2 is missing; the portable
build shows a clear message with the Microsoft download link.

## CI

Windows artifacts are built on `windows-latest` by `.github/workflows/windows-build.yml`;
cross-building Tauri from Linux is not supported.
