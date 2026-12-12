import { lookup, resolveSrv } from "node:dns/promises";
import { isIP } from "node:net";
import { MongoClient } from "mongodb";
import postgres from "postgres";
import { parseCloudDatabaseUri, assertPublicDatabaseHost, assertMongoAtlasPublicDns } from "./cloud-databases.js";

export interface DiscoveredDataset {
  datasetType: "table" | "collection";
  schemaName: string;
  datasetName: string;
  objectType: string;
  columns?: Array<{ name: string; dataType: string }>;
}

function quoteIdentifier(identifier: string): string {
  if (!identifier || identifier.length > 255 || identifier.includes("\u0000")) {
    throw new Error("Database identifier is invalid.");
  }
  return `"${identifier.replace(/"/g, '""')}"`;
}

function safeValue(value: unknown): unknown {
  if (value === null || typeof value === "boolean" || typeof value === "number") return value;
  if (typeof value === "string") return value.length > 2000 ? value.slice(0, 2000) + "…" : value;
  if (value instanceof Date) return value.toISOString();
  if (Buffer.isBuffer(value) || value instanceof Uint8Array) return "[binary data]";
  if (Array.isArray(value)) return value.slice(0, 40).map(safeValue);
  if (typeof value === "object") {
    const entries = Object.entries(value as Record<string, unknown>).slice(0, 40);
    const output: Record<string, unknown> = {};
    for (const [key, child] of entries) output[key.slice(0, 100)] = safeValue(child);
    return output;
  }
  return String(value).slice(0, 200);
}

export async function inspectCloudDatabaseDatasets(
  providerId: string,
  connectionString: string
): Promise<DiscoveredDataset[]> {
  const parsed = parseCloudDatabaseUri(providerId, connectionString);
  if (providerId === "mongodb_atlas") {
    await assertMongoAtlasPublicDns(parsed.host);
    const client = new MongoClient(parsed.uri, {
      appName: "KAAL",
      serverSelectionTimeoutMS: 8000,
      connectTimeoutMS: 7000,
      maxPoolSize: 1,
      minPoolSize: 0,
      tls: true,
      tlsInsecure: false,
      tlsAllowInvalidCertificates: false,
      srvHostValidator: (host) => host.toLowerCase().endsWith(".mongodb.net")
    });
    try {
      await client.connect();
      const database = client.db(parsed.databaseName === "default" ? undefined : parsed.databaseName);
      const names = await database.listCollections({}, { nameOnly: true }).toArray();
      return names
        .map(value => String(value.name))
        .filter(name => name && !name.startsWith("system."))
        .sort((a, b) => a.localeCompare(b))
        .slice(0, 200)
        .map(name => ({ datasetType: "collection" as const, schemaName: "", datasetName: name, objectType: "collection" }));
    } finally {
      await client.close().catch(() => undefined);
    }
  }

  const resolvedAddress = await assertPublicDatabaseHost(parsed.host);
  const sql = postgres(parsed.uri, {
    host: resolvedAddress,
    max: 1,
    connect_timeout: 7,
    idle_timeout: 1,
    ssl: { servername: parsed.host, rejectUnauthorized: true },
    prepare: false
  });
  try {
    const rows = await sql`
      SELECT table_schema, table_name, table_type
      FROM information_schema.tables
      WHERE table_type IN ('BASE TABLE', 'VIEW')
        AND table_schema NOT IN ('pg_catalog', 'information_schema')
      ORDER BY table_schema, table_name
      LIMIT 200
    `;
    return rows.map(row => ({
      datasetType: "table" as const,
      schemaName: String(row.table_schema),
      datasetName: String(row.table_name),
      objectType: String(row.table_type).toLowerCase()
    }));
  } finally {
    await sql.end({ timeout: 3 });
  }
}

export async function previewCloudDatabaseDataset(
  providerId: string,
  connectionString: string,
  dataset: DiscoveredDataset,
  maxRows: number
): Promise<{ columns: Array<{ name: string; dataType: string }>; rows: Array<Record<string, unknown>>; truncated: boolean }> {
  const parsed = parseCloudDatabaseUri(providerId, connectionString);
  const limit = Math.min(50, Math.max(1, Math.trunc(maxRows)));
  if (dataset.datasetType === "collection") {
    if (providerId !== "mongodb_atlas" || !dataset.datasetName || dataset.datasetName.startsWith("system.")) {
      throw new Error("MongoDB collection grant is invalid.");
    }
    await assertMongoAtlasPublicDns(parsed.host);
    const client = new MongoClient(parsed.uri, {
      appName: "KAAL",
      serverSelectionTimeoutMS: 8000,
      connectTimeoutMS: 7000,
      maxPoolSize: 1,
      minPoolSize: 0,
      srvHostValidator: (host) => host.toLowerCase().endsWith(".mongodb.net")
    });
    try {
      await client.connect();
      const database = client.db(parsed.databaseName === "default" ? undefined : parsed.databaseName);
      const collection = database.collection(dataset.datasetName);
      const rawRows = await collection.find({}).limit(limit + 1).toArray();
      const truncated = rawRows.length > limit;
      const rows = rawRows.slice(0, limit).map(document => safeValue(document) as Record<string, unknown>);
      const columns = [...new Set(rows.flatMap(row => Object.keys(row)))].slice(0, 40)
        .map(name => ({ name, dataType: "document field" }));
      return { columns, rows, truncated };
    } finally {
      await client.close().catch(() => undefined);
    }
  }

  if (providerId === "mongodb_atlas" || !dataset.schemaName || !dataset.datasetName) {
    throw new Error("PostgreSQL table grant is invalid.");
  }
  const resolvedAddress = await assertPublicDatabaseHost(parsed.host);
  const sql = postgres(parsed.uri, {
    host: resolvedAddress,
    max: 1,
    connect_timeout: 7,
    idle_timeout: 1,
    ssl: { servername: parsed.host, rejectUnauthorized: true },
    prepare: false
  });
  try {
    const exists = await sql`
      SELECT 1 FROM information_schema.tables
      WHERE table_schema = ${dataset.schemaName} AND table_name = ${dataset.datasetName}
        AND table_type IN ('BASE TABLE', 'VIEW')
      LIMIT 1
    `;
    if (!exists.length) throw new Error("Granted table or view no longer exists.");
    const columnRows = await sql`
      SELECT column_name, data_type
      FROM information_schema.columns
      WHERE table_schema = ${dataset.schemaName} AND table_name = ${dataset.datasetName}
      ORDER BY ordinal_position
      LIMIT 100
    `;
    const columns = columnRows.map(row => ({ name: String(row.column_name), dataType: String(row.data_type) }));
    const tableName = `${quoteIdentifier(dataset.schemaName)}.${quoteIdentifier(dataset.datasetName)}`;
    const rows = await sql.unsafe(`SELECT * FROM ${tableName} LIMIT ${limit + 1}`);
    const truncated = rows.length > limit;
    return {
      columns,
      rows: rows.slice(0, limit).map(row => safeValue(row) as Record<string, unknown>),
      truncated
    };
  } finally {
    await sql.end({ timeout: 3 });
  }
}
