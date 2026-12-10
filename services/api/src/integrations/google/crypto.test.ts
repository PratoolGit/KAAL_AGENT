import { describe, expect, it } from "vitest";
import { randomBytes } from "node:crypto";
import { decodeEncryptionKey, decryptSecret, encryptSecret } from "./crypto.js";

const key = randomBytes(32).toString("base64");

describe("Google credential encryption", () => {
  it("round-trips using AES-256-GCM", () => {
    const encrypted = encryptSecret("refresh-token-secret", key, "workspace-1:google:user-1:refresh");
    expect(encrypted).not.toContain("refresh-token-secret");
    expect(decryptSecret(encrypted, key, "workspace-1:google:user-1:refresh")).toBe("refresh-token-secret");
  });
  it("binds credentials to their account and token purpose", () => {
    const encrypted = encryptSecret("access-token-secret", key, "workspace-1:google:user-1:access");
    expect(() => decryptSecret(encrypted, key, "workspace-2:google:user-1:access")).toThrow();
    expect(() => decryptSecret(encrypted, key, "workspace-1:google:user-1:refresh")).toThrow();
  });
  it("rejects wrong keys and malformed keys", () => {
    const encrypted = encryptSecret("secret", key, "aad");
    expect(() => decryptSecret(encrypted, randomBytes(32).toString("base64"), "aad")).toThrow();
    expect(() => decodeEncryptionKey("too-short")).toThrow();
  });
  it("rejects ciphertext tampering", () => {
    const encrypted = encryptSecret("secret", key, "aad");
    const parts = encrypted.split(".");
    parts[3] = `${parts[3]}AA`;
    expect(() => decryptSecret(parts.join("."), key, "aad")).toThrow();
  });
});
