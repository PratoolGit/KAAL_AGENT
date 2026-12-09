import { createHmac } from "node:crypto";
import { describe, expect, it } from "vitest";
import { extractInboundTextEvents, verifyMetaSignature } from "./signature.js";

const secret = "local-test-secret";
const body = Buffer.from(JSON.stringify({ object: "whatsapp_business_account", entry: [{ changes: [{ value: { messages: [{ id: "wamid.1", from: "919876543210", type: "text", text: { body: "Hello KAAL" } }] } }] }] }));

describe("WhatsApp webhook validation", () => {
  it("validates Meta HMAC signatures over the original request body", () => {
    const signature = `sha256=${createHmac("sha256", secret).update(body).digest("hex")}`;
    expect(verifyMetaSignature(body, signature, secret)).toBe(true);
    expect(verifyMetaSignature(Buffer.from("tampered"), signature, secret)).toBe(false);
  });
  it("extracts only inbound text messages", () => {
    expect(extractInboundTextEvents(JSON.parse(body.toString()))).toEqual([{ id: "wamid.1", from: "919876543210", text: "Hello KAAL" }]);
  });
});
