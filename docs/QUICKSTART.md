# KAAL quick start and deployment profiles

## Recommended local profile

Requirements: Node.js 22.12 or newer. A separate PostgreSQL installation is not needed for the single-user local profile.

On Windows, install Node.js once and double-click `Start-KAAL.bat`. It installs npm dependencies when needed, runs the quick setup on first launch, starts KAAL's local services, waits for their health endpoints, and opens the UI. Run `npm run quickstart` from a terminal for the same workflow.

For a manual setup:

```bash
npm install
npm run setup
npm run dev:local
```

1. The setup wizard generates `KAAL_API_TOKEN` and `KAAL_ENCRYPTION_KEY` when they are not already present.
2. It offers presets for Groq, Gemini, and NVIDIA NIM, plus custom OpenAI-compatible endpoints. Provider keys are entered in the terminal and stored server-side in `services/api/.env`.
3. It writes `services/api/.env` with restrictive file permissions where supported. This file is ignored by Git and must never be committed or copied into browser-facing configuration.
4. The local launcher starts PGlite with persistent storage in `data/kaal`, runs the existing SQL migrations, then starts the API, worker, and Vite web app.
5. Open `http://localhost:5173` and paste the API token printed by the setup wizard into the connection dialog.

For a fast first run with one optional Groq-key prompt, use `npm run setup:quick`. The full `npm run setup` wizard remains available for multi-provider setup and custom endpoints.

The launcher binds the embedded database to loopback only. The API and worker use a one-connection pool each in this profile. Stopping KAAL does not delete the database.

## Native Windows desktop installer

Download the `KAAL-Windows-Installer` artifact from the latest successful [KAAL Windows Installer workflow](https://github.com/PratoolGit/KAAL_AGENT/actions/workflows/windows-installer.yml). Run the generated NSIS `.exe` for a current-user installation. It bundles Node.js and the KAAL local database/API/worker/web runtime; the user does not need a global Node.js or PostgreSQL installation. First launch creates the local workspace token and encryption key automatically. Open **Settings → Model Providers** to configure Groq, Gemini, NVIDIA NIM, or a custom HTTPS OpenAI-compatible endpoint without editing files or using a terminal.

The Windows artifact is Authenticode-signed only when the repository Actions secrets `WINDOWS_CERTIFICATE` (Base64 PFX) and `WINDOWS_CERTIFICATE_PASSWORD` are configured. Without them, the workflow publishes an unsigned preview and labels it as such. See [Windows installer and signing](WINDOWS_INSTALLER.md).

## Adding or changing AI providers

Run `npm run setup` again. The wizard can retain the existing provider list or replace it, then add providers for automatic fallback. The quick-start Groq model defaults to `openai/gpt-oss-120b`; verify the model entitlement and rate limits for your own provider account. The model ID can be changed during setup.

If no provider is configured, KAAL can still start and its control panel can be opened, but model-generated chat and task planning will return a provider configuration error until at least one working provider is configured.

## Cloud database and Drive connections

Open **Integrations** in KAAL. Database options include MongoDB Atlas and PostgreSQL-compatible services such as Supabase, Neon, Railway, Render, Amazon RDS, Azure Database for PostgreSQL, CockroachDB, Aiven, and a custom PostgreSQL endpoint. Paste a provider connection URI, name the connection, and select **Verify & connect**. KAAL runs a read-only connection check before storing the credential encrypted at rest. The UI never displays saved credentials.

Google Drive is connected through the existing Google Workspace OAuth flow with the limited `drive.file` scope. Reconnect an existing Google account to grant this new permission. Drive search currently returns file metadata and links for items made available to the KAAL app; it does not download or index the entire Drive.

Database connections are currently verified and stored only. No raw SQL, MongoDB query, writes, table browsing, or collection browsing are exposed to the agent. Explicit dataset/schema/collection grants and read/write approval policies are a later milestone. See [Connections Hub](CONNECTORS.md).

## Optional third-party integrations

Google Workspace and WhatsApp Business are intentionally optional. A local setup cannot bypass third-party security and consent flows.

- Google Workspace requires a Google Cloud project, enabled Gmail and Calendar APIs, OAuth Web client credentials, registered redirect URI, and user consent. See [Google Workspace setup](GOOGLE_WORKSPACE.md).
- WhatsApp Business requires Meta's official business platform setup, webhook verification, and business credentials. See [Integration guide](INTEGRATIONS.md).

These requirements do not disable KAAL's core local capabilities. They apply only when the user enables the corresponding integration.

## Hosted / multi-user profile

Do not use the embedded PGlite Socket database as a public database service. Its maintainers document that the connection multiplexer does not guarantee every regular PostgreSQL multi-client use case. For hosted or multi-user deployments:

1. Provision a regular PostgreSQL database reachable by the API and worker.
2. Set `DATABASE_URL` in `services/api/.env` using your deployment's secret manager.
3. Run `npm run db:migrate`.
4. Start the API, web app, and worker as separate processes using the existing standard scripts.
5. Keep provider keys, the Google OAuth client secret, the encryption key, and the API token in server-side secrets only.
6. Put the API and web app behind HTTPS and configure the allowed web origin.

The app schema, SQL migrations, API, worker, tool registry, model routing, approvals, Google integration, and WhatsApp integration remain shared between local and hosted profiles. Only the database hosting and startup orchestration differ.

## Data and troubleshooting

- Local database: `data/kaal`
- Server configuration and secrets: `services/api/.env`
- Local database listener: `127.0.0.1:54329`
- API: `http://localhost:3001`
- Web app: `http://localhost:5173`

If the database port is already in use, stop the other local PostgreSQL/PGlite listener or change the PGlite port in the root `dev:local` script. Do not expose port 54329 to the network.

If model chat fails, run `npm run setup` again, confirm the selected model ID is available to your provider account, and check the API terminal for the provider's failure response. Do not paste API keys into chat or browser developer tools.
