import { lookup, resolveSrv } from "node:dns/promises";
import { isIP } from "node:net";
import { MongoClient } from "mongodb";
import postgres from "postgres";

export const CLOUD_DATABASE_PROVIDERS = [
  { id: "mongodb_atlas", name: "MongoDB Atlas", engine: "mongodb", hint: "mongodb+srv://username:password@cluster.mongodb.net/database", description: "Managed MongoDB clusters on Atlas." },
  { id: "supabase", name: "Supabase", engine: "postgresql", hint: "PostgreSQL connection string from Project Settings → Database.", description: "Supabase PostgreSQL database." },
  { id: "neon", name: "Neon", engine: "postgresql", hint: "PostgreSQL connection string from the Neon dashboard.", description: "Serverless PostgreSQL." },
  { id: "railway", name: "Railway", engine: "postgresql", hint: "Public PostgreSQL connection URL from the Railway service.", description: "Managed PostgreSQL on Railway." },
  { id: "render", name: "Render", engine: "postgresql", hint: "External PostgreSQL URL from the Render dashboard.", description: "Managed PostgreSQL on Render." },
  { id: "aws_rds_postgres", name: "Amazon RDS (PostgreSQL)", engine: "postgresql", hint: "PostgreSQL endpoint and credentials from AWS RDS.", description: "PostgreSQL on Amazon RDS." },
  { id: "azure_postgres", name: "Azure Database for PostgreSQL", engine: "postgresql", hint: "PostgreSQL connection string from Azure.", description: "Managed PostgreSQL on Azure." },
  { id: "cockroachdb", name: "CockroachDB", engine: "postgresql", hint: "PostgreSQL-compatible connection string from CockroachDB.", description: "Distributed SQL with the PostgreSQL wire protocol." },
  { id: "aiven_postgres", name: "Aiven PostgreSQL", engine: "postgresql", hint: "Service URI from the Aiven console.", description: "Managed PostgreSQL on Aiven." },
  { id: "postgresql_custom", name: "Custom PostgreSQL", engine: "postgresql", hint: "postgresql://user:password@your-public-host:5432/database?sslmode=require", description: "Any publicly reachable TLS-enabled PostgreSQL-compatible service." }
] as const;

export type CloudDatabaseProviderId = typeof CLOUD_DATABASE_PROVIDERS[number]["id"];
type ParsedUri = { host: string; databaseName: string; uri: string };

const providersById = new Map<string, (typeof CLOUD_DATABASE_PROVIDERS)[number]>(
  CLOUD_DATABASE_PROVIDERS.map(provider => [provider.id, provider])
);

function isPublicAddress(address: string): boolean {
  const normalized = address.toLowerCase().split("%")[0] ?? address.toLowerCase();
  const family = isIP(normalized);
  if (family === 4) {
    const [a, b, c] = normalized.split(".").map(Number);
    if (a === undefined || b === undefined || c === undefined) return false;
    return !(
      a === 0 || a === 10 || a === 127 || a >= 224 ||
      (a === 100 && b >= 64 && b <= 127) ||
      (a === 169 && b === 254) ||
      (a === 172 && b >= 16 && b <= 31) ||
      (a === 192 && (b === 168 || (b === 0 && c === 0) || (b === 0 && c === 2))) ||
      (a === 198 && (b === 18 || b === 19 || (b === 51 && c === 100))) ||
      (a === 203 && b === 0 && c === 113)
    );
  }
  if (family === 6) {
    if (normalized.startsWith("::ffff:")) {
      const mapped = normalized.slice("::ffff:".length);
      if (isIP(mapped) === 4) return isPublicAddress(mapped);
      const groups = mapped.split(":");
      if (groups.length === 2 && groups.every(group => /^[0-9a-f]{1,4}$/.test(group))) {
        const high = Number.parseInt(groups[0]!, 16);
        const low = Number.parseInt(groups[1]!, 16);
        return isPublicAddress([
          String(high >> 8), String(high & 255), String(low >> 8), String(low & 255)
        ].join("."));
      }
      return false;
    }
    return !(
      normalized === "::" || normalized === "::1" ||
      normalized === "0:0:0:0:0:0:0:0" || normalized === "0:0:0:0:0:0:0:1" ||
      normalized.startsWith("fc") || normalized.startsWith("fd") ||
      /^fe[89ab]/.test(normalized) || normalized.startsWith("ff") ||
      normalized.startsWith("2001:db8:") || normalized.startsWith("2002:") ||
      normalized.startsWith("2001:0000:") || normalized.startsWith("64:ff9b:")
    );
  }
  return false;
}

export async function assertPublicDatabaseHost(hostname: string): Promise<string> {
  if (!hostname || hostname === "localhost" || hostname.endsWith(".localhost") ||
      hostname.endsWith(".local") || hostname.endsWith(".internal") || isIP(hostname)) {
    throw new Error("Database hosts must be public DNS names, not local or private addresses.");
  }
  let addresses: Array<{ address: string; family: number }>;
  try {
    addresses = await lookup(hostname, { all: true, verbatim: true });
  } catch {
    throw new Error("The database hostname could not be resolved. Check the host and public DNS records.");
  }
  if (!addresses.length || addresses.some(item => !isPublicAddress(item.address))) {
    throw new Error("The database hostname resolves to a private or non-public address and was blocked.");
  }
  return addresses[0]!.address;
}

export function parseCloudDatabaseUri(providerId: string, connectionString: string): ParsedUri {
  const provider = providersById.get(providerId);
  if (!provider) throw new Error("Choose a supported database provider.");
  if (connectionString.length > 2048 || /[\r\n]/.test(connectionString)) {
    throw new Error("The database connection string is invalid or too long.");
  }

  let parsed: URL;
  try {
    parsed = new URL(connectionString.trim());
  } catch {
    throw new Error("Enter a valid database connection URI.");
  }

  if (!parsed.username || !parsed.password || !parsed.hostname || parsed.hash) {
    throw new Error("The database URI must include a host and credentials, and must not contain a fragment.");
  }

  if (provider.engine === "mongodb") {
    if (parsed.protocol !== "mongodb+srv:" || !parsed.hostname.toLowerCase().endsWith(".mongodb.net")) {
      throw new Error("MongoDB Atlas requires an mongodb+srv URI whose host ends in .mongodb.net.");
    }
  } else {
    if (parsed.protocol !== "postgres:" && parsed.protocol !== "postgresql:") {
      throw new Error("This provider requires a PostgreSQL connection URI.");
    }
    if (parsed.hostname.includes(":") || parsed.hostname.endsWith(".") || isIP(parsed.hostname)) {
      throw new Error("Use a public DNS hostname for the PostgreSQL server.");
    }
  }

  let databaseName: string;
  try {
    databaseName = decodeURIComponent(parsed.pathname.replace(/^\/+/, "")) || "default";
  } catch {
    throw new Error("The database name contains invalid URI encoding.");
  }
  if (databaseName.length > 128) throw new Error("The database name is too long.");
  return { host: parsed.hostname, databaseName, uri: connectionString.trim() };
}

export async function assertMongoAtlasPublicDns(hostname: string): Promise<void> {
  await assertPublicDatabaseHost(hostname);
  let records: Awaited<ReturnType<typeof resolveSrv>>;
  try {
    records = await resolveSrv(`_mongodb._tcp.${hostname}`);
  } catch {
    throw new Error("MongoDB Atlas SRV records could not be resolved.");
  }
  if (!records.length || records.length > 20) throw new Error("MongoDB Atlas SRV record set is invalid.");
  for (const record of records) {
    if (!record.name.toLowerCase().endsWith(".mongodb.net")) {
      throw new Error("MongoDB Atlas SRV record points outside mongodb.net.");
    }
    await assertPublicDatabaseHost(record.name);
  }
}

export async function probeCloudDatabaseConnection(
  providerId: string,
  connectionString: string
): Promise<{ host: string; databaseName: string; engine: "mongodb" | "postgresql" }> {
  const parsed = parseCloudDatabaseUri(providerId, connectionString);
  const provider = providersById.get(providerId);
  if (!provider) throw new Error("Choose a supported database provider.");

  try {
    if (provider.engine === "mongodb") {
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
        await client.db(parsed.databaseName === "default" ? undefined : parsed.databaseName).command({ ping: 1 });
      } finally {
        await client.close().catch(() => undefined);
      }
    } else {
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
        await sql`SELECT 1 AS kaal_connection_test`;
      } finally {
        await sql.end({ timeout: 3 });
      }
    }
  } catch (error) {
    if (error instanceof Error && /public DNS|private or non-public|hostname could not be resolved/.test(error.message)) {
      throw error;
    }
    throw new Error("KAAL could not verify this database. Check the URI, username, password, network access list, and TLS settings.");
  }

  return { host: parsed.host, databaseName: parsed.databaseName, engine: provider.engine };
}
