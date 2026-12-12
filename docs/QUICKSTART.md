# KAAL quick start and deployment profiles

## Recommended local profile

Requirements: Node.js 22.12 or newer. A separate PostgreSQL installation is not needed for the single-user local profile.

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

The launcher binds the embedded database to loopback only. The API and worker use a one-connection pool each in this profile. Stopping KAAL does not delete the database.

## Adding or changing AI providers

Run `npm run setup` again. The wizard can retain the existing provider list or replace it, then add providers for automatic fallback. The quick-start Groq model defaults to `openai/gpt-oss-120b`; verify the model entitlement and rate limits for your own provider account. The model ID can be changed during setup.

If no provider is configured, KAAL can still start and its control panel can be opened, but model-generated chat and task planning will return a provider configuration error until at least one working provider is configured.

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
