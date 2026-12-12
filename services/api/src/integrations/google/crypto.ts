import { createCipheriv, createDecipheriv, randomBytes } from "node:crypto";

export function decodeEncryptionKey(encoded: string): Buffer {
  const value = encoded.trim();
  if (!value) throw new Error("KAAL_ENCRYPTION_KEY is required to store integration credentials.");
  const key = Buffer.from(value, "base64");
  if (key.length !== 32) throw new Error("KAAL_ENCRYPTION_KEY must be a base64-encoded 32-byte key.");
  return key;
}

export function encryptSecret(plaintext: string, encodedKey: string, associatedData: string): string {
  const key = decodeEncryptionKey(encodedKey);
  const nonce = randomBytes(12);
  const cipher = createCipheriv("aes-256-gcm", key, nonce);
  cipher.setAAD(Buffer.from(associatedData, "utf8"));
  const encrypted = Buffer.concat([cipher.update(plaintext, "utf8"), cipher.final()]);
  const tag = cipher.getAuthTag();
  return ["v1", nonce.toString("base64url"), tag.toString("base64url"), encrypted.toString("base64url")].join(".");
}

export function decryptSecret(payload: string, encodedKey: string, associatedData: string): string {
  const [version, nonceValue, tagValue, ciphertextValue, extra] = payload.split(".");
  if (version !== "v1" || !nonceValue || !tagValue || ciphertextValue === undefined || extra !== undefined) {
    throw new Error("Encrypted integration credential has an unsupported format.");
  }
  const key = decodeEncryptionKey(encodedKey);
  const nonce = Buffer.from(nonceValue, "base64url");
  const tag = Buffer.from(tagValue, "base64url");
  const ciphertext = Buffer.from(ciphertextValue, "base64url");
  if (nonce.length !== 12 || tag.length !== 16) throw new Error("Encrypted integration credential is malformed.");
  try {
    const decipher = createDecipheriv("aes-256-gcm", key, nonce);
    decipher.setAAD(Buffer.from(associatedData, "utf8"));
    decipher.setAuthTag(tag);
    return Buffer.concat([decipher.update(ciphertext), decipher.final()]).toString("utf8");
  } catch {
    throw new Error("integration credential authentication failed. Check the encryption key and credential context.");
  }
}
