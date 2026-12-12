import type { Database } from "../../db.js";
import type { AppConfig } from "../../config.js";
import { getGoogleConnectionStatus, googleApiRequest } from "./service.js";

export const GOOGLE_DRIVE_SCOPE = "https://www.googleapis.com/auth/drive.file";

interface DriveFileList {
  files?: Array<{
    id: string; name?: string; mimeType?: string; modifiedTime?: string;
    webViewLink?: string; size?: string;
  }>;
  nextPageToken?: string;
}

function escapeDriveQuery(value: string): string {
  return value.replace(/\\/g, "\\\\").replace(/'/g, "\\'");
}

export async function searchGoogleDriveFiles(
  db: Database,
  config: AppConfig,
  workspaceId: string,
  userId: string,
  query: string,
  maxResults: number
) {
  const status = await getGoogleConnectionStatus(db, config, workspaceId, userId);
  if (!status.driveEnabled) {
    throw new Error("Google Drive access is not enabled. Reconnect Google Workspace and grant the limited Drive file access scope.");
  }

  const url = new URL("https://www.googleapis.com/drive/v3/files");
  const cleanQuery = query.trim().slice(0, 200);
  const searchClause = cleanQuery
    ? ` and (name contains '${escapeDriveQuery(cleanQuery)}' or fullText contains '${escapeDriveQuery(cleanQuery)}')`
    : "";
  url.searchParams.set("q", `trashed = false${searchClause}`);
  url.searchParams.set("pageSize", String(Math.min(50, Math.max(1, maxResults))));
  url.searchParams.set("orderBy", "modifiedTime desc");
  url.searchParams.set("corpora", "user");
  url.searchParams.set("fields", "files(id,name,mimeType,modifiedTime,webViewLink,size),nextPageToken");

  const result = await googleApiRequest<DriveFileList>(db, config, workspaceId, userId, url.toString());
  const files = (result.files ?? []).map(file => ({
    id: file.id,
    name: file.name ?? "(untitled)",
    mimeType: file.mimeType ?? "application/octet-stream",
    modifiedTime: file.modifiedTime ?? null,
    webViewLink: file.webViewLink ?? null,
    size: file.size ?? null
  }));
  return { count: files.length, files, nextPageToken: result.nextPageToken ?? null };
}
