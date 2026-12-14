export interface WebBridgeDirs {
  appDataDir: string;
  appLocalDataDir: string;
  documentDir: string;
  docsRoot: string;
  homeDir: string;
  tempDir: string;
  appLogDir: string;
  resourceDir: string;
}

export interface WebBridgeMeta {
  version: string;
  platform: "linux" | "macos" | "windows";
  osType: "linux" | "macos" | "windows";
  arch: string;
  osVersion: string;
  readOnly: boolean;
  dirs: WebBridgeDirs;
}

let cachedToken: string | null = null;
let cachedMeta: WebBridgeMeta | null = null;
let metaPromise: Promise<WebBridgeMeta> | null = null;

export function getSessionToken(): string {
  if (cachedToken !== null) return cachedToken;
  if (typeof document !== "undefined") {
    const el = document.querySelector<HTMLMetaElement>(
      'meta[name="en-croissant-web-token"]',
    );
    cachedToken = el?.content ?? "";
  } else {
    cachedToken = "";
  }
  return cachedToken;
}

export function authHeaders(extra?: HeadersInit): Headers {
  const headers = new Headers(extra);
  const token = getSessionToken();
  if (token) {
    headers.set("X-Session-Token", token);
  }
  return headers;
}

export function appendTokenToUrl(url: string): string {
  const token = getSessionToken();
  if (!token) return url;
  const sep = url.includes("?") ? "&" : "?";
  return `${url}${sep}token=${encodeURIComponent(token)}`;
}

export async function apiFetch(
  url: string,
  init?: RequestInit,
): Promise<Response> {
  return window.fetch(url, {
    ...init,
    headers: authHeaders(init?.headers),
    credentials: "same-origin",
  });
}

export function getCachedMeta(): WebBridgeMeta | null {
  return cachedMeta;
}

export function loadMeta(): Promise<WebBridgeMeta> {
  if (cachedMeta) return Promise.resolve(cachedMeta);
  if (!metaPromise) {
    metaPromise = apiFetch("/api/meta")
      .then(async (res) => {
        if (!res.ok) {
          throw new Error(`Failed to fetch /api/meta (${res.status})`);
        }
        const meta = (await res.json()) as WebBridgeMeta;
        cachedMeta = meta;
        return meta;
      })
      .catch((err) => {
        metaPromise = null;
        throw err;
      });
  }
  return metaPromise;
}

// Kick off metadata fetch eagerly so synchronous helpers like platform() converge quickly.
if (typeof window !== "undefined") {
  void loadMeta().catch(() => {});
}
