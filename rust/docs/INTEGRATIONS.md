# Integrations

Each connector resolves credentials from the vault at call time, calls the official API,
only reports `connected` after a real request succeeds, and exposes typed actions that
become agent tools.

| Kind | Auth | Verification call |
| --- | --- | --- |
| `google_drive` | OAuth token | `GET /drive/v3/about` |
| `google_calendar` | OAuth token | `GET /calendar/v3/users/me/calendarList` |
| `gmail` | OAuth token | `GET /gmail/v1/users/me/profile` |
| `google_sheets` | OAuth token | `GET /v4/spreadsheets/{id}` |
| `github` | PAT | `GET /user` |
| `whatsapp_business` | token + phone id | Graph API phone-number node |
| `mongodb` | connection string | `ping` |
| `postgres` | connection string | `SELECT 1` |
| `onedrive` | OAuth token | `GET /me/drive` |
| `dropbox` | access token | `POST /2/users/get_current_account` |
| `rest` | key/header | configured health path |

WhatsApp uses the official Business Platform (Cloud API) only.

## Status

`integrations` rows keep `connected`, `last_checked_at`, `last_error`. A failed check stores
the provider message and flips the row to `error`; the UI offers "Test" to retry.

## Verification status

Google, Dropbox, OneDrive, MongoDB and Postgres paths are implemented and covered by
mock-transport tests but were not exercised against live accounts here (no credentials).
GitHub and WhatsApp follow documented REST shapes and are tested against stubs. Treat the
first real use as a smoke test.
