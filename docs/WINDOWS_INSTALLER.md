# KAAL Native Windows Installer

## What the installer contains

The Windows NSIS setup package installs the Tauri desktop shell and a private runtime bundle containing a Node.js executable, KAAL API and worker builds, the compiled web UI, PGlite Socket, and runtime dependencies. The user does not need to install Node.js, npm, a separate PostgreSQL server, or Docker.

On first launch, KAAL creates its API token and AES-256-GCM encryption key under the current Windows user's application data directory. The database files, local configuration, and runtime logs also live there and persist across app updates/uninstalls unless the user removes that data folder manually. The native app exposes a Settings form for configuring Groq, Gemini, NVIDIA NIM, or an HTTPS OpenAI-compatible endpoint. Provider keys are written to the local server configuration and not returned to the web UI. Saving a provider restarts the local KAAL services.

The local runtime binds the database and API to loopback only. The database connection profile is for one local owner. Hosted/multi-user KAAL deployments should continue to use a normal PostgreSQL service.

## Build locally on Windows

Requirements: Windows 10/11, Visual Studio C++ Build Tools (MSVC), Rust stable, and Node.js 22.12+.

From the repository root:

```powershell
npm install
npm run desktop:build:windows
```

The NSIS installer is produced under:

`apps/desktop/src-tauri/target/release/bundle/nsis/`

The prepare step stages the portable Node runtime, API/web builds, migrations, PGlite Socket, and production npm dependencies in `apps/desktop/src-tauri/resources/runtime`. This staging directory and Cargo output are ignored by Git.

## GitHub Actions build and signing

The workflow `.github/workflows/windows-installer.yml` builds a 64-bit Windows NSIS installer and uploads it as the `KAAL-Windows-Installer` workflow artifact.

To enable Authenticode signing, add these repository-level GitHub Actions secrets:

- `WINDOWS_CERTIFICATE`: Base64-encoded PFX containing a code-signing certificate and its private key.
- `WINDOWS_CERTIFICATE_PASSWORD`: the PFX export password.

PowerShell can produce the Base64 value locally:

```powershell
[Convert]::ToBase64String([IO.File]::ReadAllBytes(".\certificate.pfx"))
```

Keep the PFX and password private. Never commit the certificate or the Base64 output to the repository. The workflow imports the certificate into the Windows signing certificate store, configures the certificate thumbprint in Tauri's bundle settings, builds the installer, and checks the resulting Authenticode signature.

Without both secrets, the workflow still creates an unsigned preview installer and marks it as unsigned. A self-signed certificate is not a substitute for a certificate chain trusted by Windows. A trusted publisher signature must come from a legitimate code-signing certificate issued to the publisher. Signing does not guarantee an immediate SmartScreen reputation exemption for a new publisher or binary.

## First launch

1. Install KAAL using the NSIS `.exe`.
2. Launch KAAL from the Start Menu or desktop shortcut.
3. Open **Settings → Model Providers**, choose a provider, enter the model and API key, and save.
4. KAAL restarts its local services and reconnects automatically. The key remains in the app's local data directory.
5. Add cloud databases and Google Workspace from **Integrations** as needed.

Google OAuth still needs a Google Cloud OAuth client and registered callback configuration on the local API. See [Google Workspace setup](GOOGLE_WORKSPACE.md).
