import type { Database } from "../db.js";
import type { AppConfig } from "../config.js";
import { decryptSecret } from "./google/crypto.js";
import { CLOUD_DATABASE_PROVIDERS } from "./cloud-databases.js";
import {
  inspectCloudDatabaseDatasets,
  previewCloudDatabaseDataset,
  type DiscoveredDataset
} from "./database-explorer.js";

function secretAad(workspaceId: string, connectionId: string): string {
  return `kaal:${workspaceId}:cloud-database:${connectionId}:uri:v1`;
}

export interface OwnedCloudDatabaseConnection {
  id: string;
  providerId: string;
  name: string;
  engine: "mongodb" | "postgresql";
  host: string;
  databaseName: string;
  uri: string;
}

export async function getOwnedCloudDatabaseConnection(
  db: Database,
  config: AppConfig,
  workspaceId: string,
  userId: string,
  connectionId: string
): Promise<OwnedCloudDatabaseConnection | null> {
  const [row] = await db`
    SELECT id, provider_id, name, engine, host, database_name, secret_encrypted, status
    FROM cloud_database_connections
    WHERE id = ${connectionId}::uuid AND workspace_id = ${workspaceId}::uuid AND user_id = ${userId}::uuid
  `;
  if (!row) return null;
  const value = row as {
    id: string; provider_id: string; name: string; engine: "mongodb" | "postgresql";
    host: string; database_name: string; secret_encrypted: string; status: string;
  };
  if (value.status !== "connected") throw new Error("Reconnect this database before browsing it.");
  if (!CLOUD_DATABASE_PROVIDERS.some(provider => provider.id === value.provider_id)) {
    throw new Error("This saved database provider is no longer supported.");
  }
  if (!config.google.encryptionKey) throw new Error("KAAL's integration credential vault is unavailable.");
  const uri = decryptSecret(value.secret_encrypted, config.google.encryptionKey, secretAad(workspaceId, value.id));
  return {
    id: value.id, providerId: value.provider_id, name: value.name, engine: value.engine,
    host: value.host, databaseName: value.database_name, uri
  };
}

export async function listCloudDatabaseDatasets(
  db: Database,
  config: AppConfig,
  workspaceId: string,
  userId: string,
  connectionId: string
) {
  const connection = await getOwnedCloudDatabaseConnection(db, config, workspaceId, userId, connectionId);
  if (!connection) return null;
  const [datasets, grants] = await Promise.all([
    inspectCloudDatabaseDatasets(connection.providerId, connection.uri),
    db`
      SELECT id, dataset_type, schema_name, dataset_name
      FROM cloud_database_dataset_grants
      WHERE connection_id = ${connection.id}::uuid AND workspace_id = ${workspaceId}::uuid
        AND user_id = ${userId}::uuid
    `
  ]);
  const grantMap = new Map<string, { id: string }>();
  for (const raw of grants) {
    const row = raw as { id: string; dataset_type: string; schema_name: string; dataset_name: string };
    grantMap.set(`${row.dataset_type}\u0000${row.schema_name}\u0000${row.dataset_name}`, { id: row.id });
  }
  return datasets.map(dataset => {
    const grant = grantMap.get(`${dataset.datasetType}\u0000${dataset.schemaName}\u0000${dataset.datasetName}`);
    return { ...dataset, granted: Boolean(grant), grantId: grant?.id ?? null, accessMode: grant ? "read_only" : null };
  });
}

export async function validateCloudDatabaseDataset(
  connection: OwnedCloudDatabaseConnection,
  dataset: DiscoveredDataset
): Promise<boolean> {
  const discovered = await inspectCloudDatabaseDatasets(connection.providerId, connection.uri);
  return discovered.some(item =>
    item.datasetType === dataset.datasetType &&
    item.schemaName === dataset.schemaName &&
    item.datasetName === dataset.datasetName
  );
}

export async function listAccessibleCloudDatabaseDatasets(
  db: Database,
  workspaceId: string,
  userId: string,
  limit = 50
) {
  return db`
    SELECT g.id AS grant_id, g.connection_id, c.name AS connection_name, c.provider_id,
           c.engine, c.host, c.database_name, g.dataset_type, g.schema_name, g.dataset_name,
           g.access_mode, g.granted_at
    FROM cloud_database_dataset_grants g
    JOIN cloud_database_connections c ON c.id = g.connection_id
    WHERE g.workspace_id = ${workspaceId}::uuid AND g.user_id = ${userId}::uuid
      AND c.status = 'connected'
    ORDER BY g.granted_at DESC
    LIMIT ${Math.min(100, Math.max(1, limit))}
  `;
}

export async function previewGrantedCloudDatabaseDataset(
  db: Database,
  config: AppConfig,
  workspaceId: string,
  userId: string,
  grantId: string,
  maxRows: number
) {
  const [grant] = await db`
    SELECT g.id, g.connection_id, g.dataset_type, g.schema_name, g.dataset_name,
           c.provider_id, c.secret_encrypted, c.status
    FROM cloud_database_dataset_grants g
    JOIN cloud_database_connections c ON c.id = g.connection_id
    WHERE g.id = ${grantId}::uuid AND g.workspace_id = ${workspaceId}::uuid
      AND g.user_id = ${userId}::uuid AND c.status = 'connected'
    LIMIT 1
  `;
  if (!grant) throw new Error("Dataset access has not been granted or has been revoked.");
  const row = grant as {
    id: string; connection_id: string; dataset_type: "table" | "collection";
    schema_name: string; dataset_name: string; provider_id: string; secret_encrypted: string; status: string;
  };
  const provider = CLOUD_DATABASE_PROVIDERS.find(item => item.id === row.provider_id);
  if (!provider) throw new Error("This database provider is no longer supported.");
  if (!config.google.encryptionKey) throw new Error("KAAL's integration credential vault is unavailable.");
  const uri = decryptSecret(row.secret_encrypted, config.google.encryptionKey, secretAad(workspaceId, row.connection_id));
  const dataset: DiscoveredDataset = {
    datasetType: row.dataset_type,
    schemaName: row.schema_name,
    datasetName: row.dataset_name,
    objectType: row.dataset_type
  };
  return previewCloudDatabaseDataset(provider.id, uri, dataset, maxRows);
}
