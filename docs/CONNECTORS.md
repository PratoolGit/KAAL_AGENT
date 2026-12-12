# KAAL Connections Hub

## Connection types

KAAL presents cloud data sources in one Connections area, but keeps each protocol and permission boundary separate.

### Database connections

The first database adapters support:

- MongoDB Atlas through the official MongoDB Node.js driver and an Atlas `mongodb+srv://` URI.
- PostgreSQL-compatible services through the existing PostgreSQL wire-protocol client: Supabase, Neon, Railway, Render, Amazon RDS for PostgreSQL, Azure Database for PostgreSQL, CockroachDB, Aiven PostgreSQL, and a custom PostgreSQL endpoint.

Supabase and Neon can be connected using their PostgreSQL database connection strings. The connection test only performs a database ping / `SELECT 1`; it does not enumerate tables, read business data, or write records. Connections are encrypted at rest with the KAAL integration encryption key (AES-256-GCM). The UI and API never return the submitted URI or password.

Remote PostgreSQL connections require TLS. KAAL rejects local/private PostgreSQL host addresses and checks that the host resolves to public addresses before connecting. MongoDB Atlas connections are restricted to Atlas SRV hostnames ending in `.mongodb.net`. Keep the provider's IP/network allowlist restricted to the KAAL server's outbound IP wherever possible.

### Google Drive

Google Drive uses the existing Google Workspace OAuth connection. KAAL requests only the `drive.file` scope for its initial Drive connector, in addition to existing Gmail and Calendar scopes. This is intentionally narrower than full Drive read access: the connector can list/search files created by KAAL or explicitly opened/shared with KAAL. Full-drive indexing is not enabled.

After granting Drive access, use the Drive search in **Integrations** or ask KAAL to find matching Drive files. The initial connector returns file metadata and links; it does not download file content or index all of Drive. Google accounts already connected before this release must reconnect and consent to the additional Drive permission.

## Security and current limits

- Connection secrets are encrypted on the API server with AES-256-GCM and are never included in API responses.
- Database connection tests are read-only and limited to a ping / `SELECT 1`.
- A saved database connection is not automatically available to the model. The owner must inspect and explicitly grant individual tables/views or collections as read-only datasets.
- The planner gets two bounded tools only when grants exist: list accessible datasets and preview records using a grant ID. It cannot submit SQL text, MongoDB query filters, update operations, or delete operations.
- Grants are revocable and checked again at tool execution time. The current external database adapter still depends on the configured database account's permissions, so use a least-privilege database account with SELECT/list/find permissions.
- PostgreSQL-compatible host coverage depends on each provider exposing a standard PostgreSQL connection URI and allowing the KAAL server's network connection. Provider-specific IAM-only authentication, private networking, and custom CA bundles are not yet implemented.
- MySQL/PlanetScale, Firebase/Firestore, Redis, S3, OneDrive, Dropbox, and full-drive Google indexing are not included in this milestone.


## Database explorer and agent access

Open **Integrations → Cloud Databases → Explore** to inspect a saved connection. KAAL discovers up to 200 user tables/views for PostgreSQL-compatible services or collections for MongoDB Atlas. Select **Grant read access** beside the exact dataset you want KAAL to use. The row shows a read-only grant; use **Preview** for a bounded sample (maximum 50 records) or **Revoke** to remove the grant.

The planner is given only `database.list_accessible` and `database.preview_dataset` when the owner has active grants. Both are read-only and accept a grant identifier rather than user-supplied SQL or MongoDB filters. These tools do not perform inserts, updates, deletes, DDL, arbitrary aggregation pipelines, exports, or bulk downloads. The configured database account should itself be read-only where possible.

For MongoDB Atlas, KAAL validates the SRV host and SRV target DNS names before connecting and uses the MongoDB driver's TLS verification. For PostgreSQL-compatible hosts, KAAL validates public DNS, pins the connection to a validated address, and verifies TLS against the original hostname. Network egress filtering should still be configured on the KAAL host.
