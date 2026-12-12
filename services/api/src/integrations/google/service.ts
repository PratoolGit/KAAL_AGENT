import { createHash } from "node:crypto";
import type { Database } from "../../db.js";
import type { AppConfig } from "../../config.js";
import { randomToken, sha256 } from "../../security.js";
import { decodeEncryptionKey, decryptSecret, encryptSecret } from "./crypto.js";

export const GOOGLE_SCOPES = [
  "openid",
  "email",
  "profile",
  "https://www.googleapis.com/auth/gmail.readonly",
  "https://www.googleapis.com/auth/gmail.compose",
  "https://www.googleapis.com/auth/calendar.events.owned.readonly",
  "https://www.googleapis.com/auth/calendar.events.owned",
  "https://www.googleapis.com/auth/drive.file"
] as const;

interface GoogleTokenResponse {
  access_token?: string;
  refresh_token?: string;
  expires_in?: number;
  scope?: string;
  token_type?: string;
  error?: string;
}
interface GoogleProfile { sub?: string; email?: string; email_verified?: boolean; name?: string }
interface GoogleConnectionRow {
  id: string; workspace_id: string; user_id: string; provider_account_id: string;
  account_email: string; scopes: string[]; access_token_encrypted: string;
  refresh_token_encrypted: string | null; access_token_expires_at: string; status: string;
}
export interface GooglePrincipal { workspaceId: string; userId: string }

function assertGoogleConfigured(config: AppConfig): void {
  if (!config.google.clientId || !config.google.clientSecret || !config.google.redirectUri) {
    throw new Error("Google OAuth is not configured. Set KAAL_GOOGLE_CLIENT_ID, KAAL_GOOGLE_CLIENT_SECRET and KAAL_GOOGLE_REDIRECT_URI.");
  }
  decodeEncryptionKey(config.google.encryptionKey);
}
function tokenAad(workspaceId: string, accountId: string, kind: "access" | "refresh"): string {
  return `kaal:${workspaceId}:google:${accountId}:${kind}:v1`;
}
async function postTokenForm(url: string, body: URLSearchParams): Promise<GoogleTokenResponse> {
  const response = await fetch(url, {
    method: "POST",
    headers: { "content-type": "application/x-www-form-urlencoded", accept: "application/json" },
    body,
    signal: AbortSignal.timeout(20000)
  });
  const data = await response.json().catch(() => ({})) as GoogleTokenResponse;
  if (!response.ok) {
    const reason = typeof data.error === "string" ? data.error : `HTTP ${response.status}`;
    throw new Error(`Google OAuth token request failed (${reason}).`);
  }
  return data;
}
function checkGrantedScopes(scopes: string[]): void {
  const granted = new Set(scopes);
  const missing = GOOGLE_SCOPES.filter(scope => !granted.has(scope));
  if (missing.length) throw new Error("Google did not grant all requested KAAL permissions. Reconnect and approve the requested Gmail and Calendar permissions.");
}

export async function createGoogleAuthorizationUrl(db: Database, config: AppConfig, principal: GooglePrincipal): Promise<string> {
  assertGoogleConfigured(config);
  await db`DELETE FROM google_oauth_states WHERE expires_at < now() OR consumed_at < now() - interval '1 day'`;
  const state = randomToken(32);
  const verifier = randomToken(32);
  const challenge = createHash("sha256").update(verifier).digest("base64url");
  await db`
    INSERT INTO google_oauth_states (state_hash, code_verifier, workspace_id, user_id, expires_at)
    VALUES (${sha256(state)}, ${verifier}, ${principal.workspaceId}::uuid, ${principal.userId}::uuid, now() + interval '10 minutes')
  `;
  const url = new URL("https://accounts.google.com/o/oauth2/v2/auth");
  url.searchParams.set("client_id", config.google.clientId);
  url.searchParams.set("redirect_uri", config.google.redirectUri);
  url.searchParams.set("response_type", "code");
  url.searchParams.set("scope", GOOGLE_SCOPES.join(" "));
  url.searchParams.set("state", state);
  url.searchParams.set("code_challenge", challenge);
  url.searchParams.set("code_challenge_method", "S256");
  url.searchParams.set("access_type", "offline");
  url.searchParams.set("include_granted_scopes", "true");
  url.searchParams.set("prompt", "consent");
  return url.toString();
}

async function consumeOAuthState(db: Database, state: string) {
  return db`
    UPDATE google_oauth_states SET consumed_at = now()
    WHERE state_hash = ${sha256(state)} AND consumed_at IS NULL AND expires_at > now()
    RETURNING workspace_id, user_id, code_verifier
  `;
}
export async function discardGoogleOAuthState(db: Database, state: string): Promise<void> {
  if (!state || state.length > 256) return;
  await consumeOAuthState(db, state);
}

export async function completeGoogleOAuth(db: Database, config: AppConfig, state: string, code: string): Promise<void> {
  assertGoogleConfigured(config);
  if (!state || state.length > 256 || !code || code.length > 4096) throw new Error("Google authorization response is invalid.");
  const states = await consumeOAuthState(db, state);
  if (!states.length) throw new Error("Google authorization state is invalid, expired, or already used.");
  const oauthState = states[0] as { workspace_id: string; user_id: string; code_verifier: string };
  const tokens = await postTokenForm("https://oauth2.googleapis.com/token", new URLSearchParams({
    code, client_id: config.google.clientId, client_secret: config.google.clientSecret,
    redirect_uri: config.google.redirectUri, grant_type: "authorization_code",
    code_verifier: oauthState.code_verifier
  }));
  if (!tokens.access_token || !tokens.expires_in) throw new Error("Google did not return a usable access token.");
  const scopes = tokens.scope?.split(" ").filter(Boolean) ?? [...GOOGLE_SCOPES];
  checkGrantedScopes(scopes);

  const profileResponse = await fetch("https://openidconnect.googleapis.com/v1/userinfo", {
    headers: { authorization: `Bearer ${tokens.access_token}`, accept: "application/json" },
    signal: AbortSignal.timeout(15000)
  });
  const profile = await profileResponse.json().catch(() => ({})) as GoogleProfile;
  if (!profileResponse.ok || !profile.sub || !profile.email || profile.email_verified !== true) {
    throw new Error("Google account identity could not be verified.");
  }

  const existingRows = await db`
    SELECT refresh_token_encrypted FROM oauth_connections
    WHERE workspace_id = ${oauthState.workspace_id}::uuid
      AND provider = 'google' AND provider_account_id = ${profile.sub} AND status = 'active'
    LIMIT 1
  `;
  const existing = existingRows[0] as { refresh_token_encrypted: string | null } | undefined;
  const refreshAad = tokenAad(oauthState.workspace_id, profile.sub, "refresh");
  const refreshEncrypted = tokens.refresh_token
    ? encryptSecret(tokens.refresh_token, config.google.encryptionKey, refreshAad)
    : existing?.refresh_token_encrypted ?? null;
  if (!refreshEncrypted) {
    throw new Error("Google did not issue a refresh token. Reconnect and approve offline access so KAAL can securely refresh your connection.");
  }
  const accessEncrypted = encryptSecret(tokens.access_token, config.google.encryptionKey, tokenAad(oauthState.workspace_id, profile.sub, "access"));
  const expiresAt = new Date(Date.now() + tokens.expires_in * 1000).toISOString();

  // This alpha allows one Google account per owner workspace. Do not leave a previously
  // connected account active when the owner chooses a different account.
  const previousConnections = await db`
    SELECT id, provider_account_id, refresh_token_encrypted
    FROM oauth_connections
    WHERE workspace_id = ${oauthState.workspace_id}::uuid
      AND user_id = ${oauthState.user_id}::uuid
      AND provider = 'google' AND status = 'active'
      AND provider_account_id <> ${profile.sub}
  `;
  for (const previous of previousConnections) {
    const row = previous as { id: string; provider_account_id: string; refresh_token_encrypted: string | null };
    if (row.refresh_token_encrypted) {
      try {
        const oldRefresh = decryptSecret(
          row.refresh_token_encrypted, config.google.encryptionKey,
          tokenAad(oauthState.workspace_id, row.provider_account_id, "refresh")
        );
        await fetch("https://oauth2.googleapis.com/revoke", {
          method: "POST",
          headers: { "content-type": "application/x-www-form-urlencoded" },
          body: new URLSearchParams({ token: oldRefresh }),
          signal: AbortSignal.timeout(10000)
        });
      } catch {
        // Revoke locally even when remote revocation is temporarily unavailable.
      }
    }
    await db`
      UPDATE oauth_connections
      SET status = 'revoked', access_token_encrypted = '', refresh_token_encrypted = NULL, updated_at = now()
      WHERE id = ${row.id}::uuid
    `;
  }

  await db`
    INSERT INTO oauth_connections (
      workspace_id, user_id, provider, provider_account_id, account_email, scopes,
      access_token_encrypted, refresh_token_encrypted, access_token_expires_at, status, connected_at, updated_at
    )
    VALUES (
      ${oauthState.workspace_id}::uuid, ${oauthState.user_id}::uuid, 'google', ${profile.sub},
      ${profile.email}, ${scopes}, ${accessEncrypted}, ${refreshEncrypted},
      ${expiresAt}, 'active', now(), now()
    )
    ON CONFLICT (workspace_id, provider, provider_account_id)
    DO UPDATE SET
      user_id = EXCLUDED.user_id, account_email = EXCLUDED.account_email, scopes = EXCLUDED.scopes,
      access_token_encrypted = EXCLUDED.access_token_encrypted,
      refresh_token_encrypted = EXCLUDED.refresh_token_encrypted,
      access_token_expires_at = EXCLUDED.access_token_expires_at,
      status = 'active', connected_at = now(), updated_at = now()
  `;
}

async function findGoogleConnection(db: Database, workspaceId: string, userId: string): Promise<GoogleConnectionRow | null> {
  const rows = await db`
    SELECT id, workspace_id, user_id, provider_account_id, account_email, scopes,
           access_token_encrypted, refresh_token_encrypted, access_token_expires_at, status
    FROM oauth_connections
    WHERE workspace_id = ${workspaceId}::uuid AND user_id = ${userId}::uuid
      AND provider = 'google' AND status = 'active'
    ORDER BY connected_at DESC LIMIT 1
  `;
  return (rows[0] as GoogleConnectionRow | undefined) ?? null;
}

export async function getGoogleConnectionStatus(db: Database, config: AppConfig, workspaceId: string, userId: string) {
  const rows = await db`
    SELECT account_email, scopes, status, connected_at
    FROM oauth_connections
    WHERE workspace_id = ${workspaceId}::uuid AND user_id = ${userId}::uuid AND provider = 'google'
    ORDER BY connected_at DESC LIMIT 1
  `;
  const row = rows[0] as { account_email: string; scopes: string[]; status: string; connected_at: string } | undefined;
  return {
    configured: Boolean(config.google.clientId && config.google.clientSecret && config.google.redirectUri && config.google.encryptionKey),
    connected: row?.status === "active",
    status: row?.status ?? "not_connected",
    email: row?.account_email ?? null,
    scopes: row?.scopes ?? [],
    driveEnabled: Boolean(row?.scopes?.includes("https://www.googleapis.com/auth/drive.file")),
    connectedAt: row?.connected_at ? new Date(row.connected_at).toISOString() : null
  };
}

async function refreshGoogleAccessToken(db: Database, config: AppConfig, connection: GoogleConnectionRow): Promise<string> {
  if (!connection.refresh_token_encrypted) throw new Error("Google connection requires reauthorization.");
  const refresh = decryptSecret(
    connection.refresh_token_encrypted, config.google.encryptionKey,
    tokenAad(connection.workspace_id, connection.provider_account_id, "refresh")
  );
  let tokens: GoogleTokenResponse;
  try {
    tokens = await postTokenForm("https://oauth2.googleapis.com/token", new URLSearchParams({
      client_id: config.google.clientId, client_secret: config.google.clientSecret,
      refresh_token: refresh, grant_type: "refresh_token"
    }));
  } catch (error) {
    const message = error instanceof Error ? error.message : "";
    if (message.includes("invalid_grant")) {
      await db`UPDATE oauth_connections SET status = 'reauthorization_required', updated_at = now() WHERE id = ${connection.id}::uuid`;
      throw new Error("Google authorization expired or was revoked. Reconnect the Google account.");
    }
    throw error;
  }
  if (!tokens.access_token || !tokens.expires_in) throw new Error("Google did not return a refreshed access token.");
  const accessEncrypted = encryptSecret(
    tokens.access_token, config.google.encryptionKey,
    tokenAad(connection.workspace_id, connection.provider_account_id, "access")
  );
  const refreshEncrypted = tokens.refresh_token
    ? encryptSecret(tokens.refresh_token, config.google.encryptionKey, tokenAad(connection.workspace_id, connection.provider_account_id, "refresh"))
    : connection.refresh_token_encrypted;
  await db`
    UPDATE oauth_connections
    SET access_token_encrypted = ${accessEncrypted}, refresh_token_encrypted = ${refreshEncrypted},
        access_token_expires_at = ${new Date(Date.now() + tokens.expires_in * 1000).toISOString()}, updated_at = now()
    WHERE id = ${connection.id}::uuid
  `;
  return tokens.access_token;
}

export async function getGoogleAccessToken(db: Database, config: AppConfig, workspaceId: string, userId: string, forceRefresh = false): Promise<string> {
  assertGoogleConfigured(config);
  const connection = await findGoogleConnection(db, workspaceId, userId);
  if (!connection) throw new Error("Connect a Google account in Integrations before using Gmail or Calendar.");
  if (!forceRefresh && new Date(connection.access_token_expires_at).getTime() > Date.now() + 120000) {
    return decryptSecret(
      connection.access_token_encrypted, config.google.encryptionKey,
      tokenAad(connection.workspace_id, connection.provider_account_id, "access")
    );
  }
  return refreshGoogleAccessToken(db, config, connection);
}

export async function googleApiRequest<T>(
  db: Database, config: AppConfig, workspaceId: string, userId: string,
  endpoint: string, init: RequestInit = {}
): Promise<T> {
  const url = new URL(endpoint);
  if (!["https://gmail.googleapis.com", "https://www.googleapis.com"].includes(url.origin)) {
    throw new Error("Google connector refused an untrusted API origin.");
  }
  const send = async (token: string) => {
    const headers = new Headers(init.headers);
    headers.set("accept", "application/json");
    headers.set("authorization", `Bearer ${token}`);
    return fetch(url, { ...init, headers, signal: init.signal ?? AbortSignal.timeout(20000) });
  };
  let response = await send(await getGoogleAccessToken(db, config, workspaceId, userId));
  if (response.status === 401) response = await send(await getGoogleAccessToken(db, config, workspaceId, userId, true));
  if (!response.ok) throw new Error(`Google API request failed (HTTP ${response.status}).`);
  if (response.status === 204) return null as T;
  return await response.json() as T;
}

export async function disconnectGoogle(db: Database, config: AppConfig, workspaceId: string, userId: string): Promise<boolean> {
  const connections = await db`
    SELECT id, provider_account_id, refresh_token_encrypted
    FROM oauth_connections
    WHERE workspace_id = ${workspaceId}::uuid AND user_id = ${userId}::uuid
      AND provider = 'google' AND status <> 'revoked'
    ORDER BY connected_at DESC
  `;
  if (!connections.length) return false;
  for (const raw of connections) {
    const connection = raw as { id: string; provider_account_id: string; refresh_token_encrypted: string | null };
    if (connection.refresh_token_encrypted) {
      try {
        const refresh = decryptSecret(
          connection.refresh_token_encrypted, config.google.encryptionKey,
          tokenAad(workspaceId, connection.provider_account_id, "refresh")
        );
        await fetch("https://oauth2.googleapis.com/revoke", {
          method: "POST",
          headers: { "content-type": "application/x-www-form-urlencoded" },
          body: new URLSearchParams({ token: refresh }),
          signal: AbortSignal.timeout(10000)
        });
      } catch {
        // Local credentials are always removed even if Google's revoke endpoint is unavailable.
      }
    }
    await db`
      UPDATE oauth_connections
      SET status = 'revoked', access_token_encrypted = '', refresh_token_encrypted = NULL, updated_at = now()
      WHERE id = ${connection.id}::uuid
    `;
  }
  return true;
}

export function googleCallbackRedirect(config: AppConfig, result: "connected" | "error"): string {
  const url = new URL("/", config.google.webAppUrl);
  url.searchParams.set("google", result);
  return url.toString();
}
