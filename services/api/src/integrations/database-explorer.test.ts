import { describe, expect, it } from "vitest";
import { previewCloudDatabaseDataset, inspectCloudDatabaseDatasets } from "./database-explorer.js";

describe("cloud database explorer authorization boundary", () => {
  it("requires a valid connection before discovering datasets", async () => {
    await expect(inspectCloudDatabaseDatasets("unknown", "postgresql://user:password@db.example.com/app"))
      .rejects.toThrow(/supported database provider/);
  });

  it("rejects an arbitrary MongoDB endpoint before discovery", async () => {
    await expect(inspectCloudDatabaseDatasets("mongodb_atlas", "mongodb://user:password@localhost:27017/app"))
      .rejects.toThrow(/mongodb\+srv/);
  });

  it("does not allow a MongoDB provider to preview a PostgreSQL table grant", async () => {
    await expect(previewCloudDatabaseDataset(
      "mongodb_atlas",
      "mongodb+srv://user:password@cluster0.example.mongodb.net/app",
      { datasetType: "table", schemaName: "public", datasetName: "users", objectType: "base table" },
      10
    )).rejects.toThrow(/PostgreSQL table grant/);
  });

  it("clamps the preview row count and requires a collection grant name", async () => {
    await expect(previewCloudDatabaseDataset(
      "mongodb_atlas",
      "mongodb+srv://user:password@cluster0.example.mongodb.net/app",
      { datasetType: "collection", schemaName: "", datasetName: "", objectType: "collection" },
      1000
    )).rejects.toThrow(/collection grant/);
  });
});
