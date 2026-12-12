import { describe, expect, it } from "vitest";
import { CLOUD_DATABASE_PROVIDERS, parseCloudDatabaseUri } from "./cloud-databases.js";

describe("cloud database connection catalog and URI validation", () => {
  it("offers MongoDB Atlas and multiple managed PostgreSQL providers", () => {
    expect(CLOUD_DATABASE_PROVIDERS.map(provider => provider.id)).toContain("mongodb_atlas");
    expect(CLOUD_DATABASE_PROVIDERS.map(provider => provider.id)).toEqual(expect.arrayContaining([
      "supabase", "neon", "railway", "render", "aws_rds_postgres", "azure_postgres",
      "cockroachdb", "aiven_postgres", "postgresql_custom"
    ]));
  });

  it("accepts a MongoDB Atlas SRV URI without exposing the credential fields", () => {
    const parsed = parseCloudDatabaseUri(
      "mongodb_atlas",
      "mongodb+srv://kaal-user:p%40ssword@cluster0.example.mongodb.net/appdata?retryWrites=true&w=majority"
    );
    expect(parsed.host).toBe("cluster0.example.mongodb.net");
    expect(parsed.databaseName).toBe("appdata");
    expect(parsed.uri).toContain("p%40ssword");
  });

  it("requires Atlas SRV hostnames instead of arbitrary MongoDB endpoints", () => {
    expect(() => parseCloudDatabaseUri(
      "mongodb_atlas",
      "mongodb://user:password@localhost:27017/appdata"
    )).toThrow(/mongodb\+srv/);
    expect(() => parseCloudDatabaseUri(
      "mongodb_atlas",
      "mongodb+srv://user:password@attacker.example/appdata"
    )).toThrow(/.mongodb.net/);
  });

  it("accepts secure PostgreSQL-compatible URIs for hosted providers", () => {
    const parsed = parseCloudDatabaseUri(
      "supabase",
      "postgresql://postgres:encoded%40password@db.example.com:5432/postgres?sslmode=require"
    );
    expect(parsed.host).toBe("db.example.com");
    expect(parsed.databaseName).toBe("postgres");
  });

  it("rejects local, private, unsupported, and credential-free database URIs", () => {
    expect(() => parseCloudDatabaseUri(
      "neon",
      "postgresql://postgres:password@127.0.0.1:5432/app"
    )).toThrow(/public DNS hostname/);
    expect(() => parseCloudDatabaseUri(
      "provider-does-not-exist",
      "postgresql://postgres:password@db.example.com/app"
    )).toThrow(/supported database provider/);
    expect(() => parseCloudDatabaseUri(
      "postgresql_custom",
      "postgresql://postgres@db.example.com/app"
    )).toThrow(/credentials/);
    expect(() => parseCloudDatabaseUri(
      "postgresql_custom",
      "mysql://user:password@db.example.com/app"
    )).toThrow(/PostgreSQL/);
    expect(() => parseCloudDatabaseUri(
      "postgresql_custom",
      "postgresql://user:password@db.example.com/bad%2"
    )).toThrow(/invalid URI encoding/);
  });
});
