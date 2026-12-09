import { createHash, randomBytes, timingSafeEqual } from "node:crypto";
import type { FastifyReply, FastifyRequest } from "fastify";
import type { AppConfig } from "./config.js";

export interface KaalPrincipal {
  userId: string;
  workspaceId: string;
}

declare module "fastify" {
  interface FastifyRequest {
    kaalPrincipal?: KaalPrincipal;
    rawBody?: Buffer;
  }
}

export function constantTimeEqual(left: string | Buffer, right: string | Buffer): boolean {
  const a = Buffer.from(left);
  const b = Buffer.from(right);
  return a.length === b.length && timingSafeEqual(a, b);
}

export function makeApiAuth(config: AppConfig) {
  return async function apiAuth(request: FastifyRequest, reply: FastifyReply): Promise<void> {
    const header = request.headers.authorization ?? "";
    const token = header.startsWith("Bearer ") ? header.slice(7) : "";
    if (!config.apiToken || !constantTimeEqual(token, config.apiToken)) {
      await reply.code(401).send({ success: false, error: { code: "unauthorized", message: "A valid KAAL session token is required." } });
      return;
    }
    request.kaalPrincipal = { userId: config.ownerId, workspaceId: config.workspaceId };
  };
}

export function sha256(value: string): string {
  return createHash("sha256").update(value).digest("hex");
}

export function randomToken(bytes = 32): string {
  return randomBytes(bytes).toString("base64url");
}

export function requirePrincipal(request: FastifyRequest): KaalPrincipal {
  if (!request.kaalPrincipal) throw new Error("Authenticated KAAL principal is missing.");
  return request.kaalPrincipal;
}
