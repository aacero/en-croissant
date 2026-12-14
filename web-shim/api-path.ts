import { loadMeta } from "./session";

export enum BaseDirectory {
  Audio = 1,
  Cache = 2,
  Config = 3,
  Data = 4,
  LocalData = 5,
  Document = 6,
  Download = 7,
  Picture = 8,
  Public = 9,
  Video = 10,
  Resource = 11,
  Temp = 12,
  AppConfig = 13,
  AppData = 14,
  AppLocalData = 15,
  AppCache = 16,
  AppLog = 17,
  Desktop = 18,
  Executable = 19,
  Font = 20,
  Home = 21,
  Runtime = 22,
  Template = 23,
}

function normalizePosix(path: string): string {
  const isAbs = path.startsWith("/");
  const parts = path.split("/");
  const stack: string[] = [];
  for (const part of parts) {
    if (!part || part === ".") continue;
    if (part === "..") {
      if (stack.length > 0 && stack[stack.length - 1] !== "..") {
        stack.pop();
      } else if (!isAbs) {
        stack.push("..");
      }
    } else {
      stack.push(part);
    }
  }
  const joined = stack.join("/");
  return isAbs ? `/${joined}` : joined || ".";
}

export function sep(): string {
  return "/";
}

export function delimiter(): string {
  return ":";
}

export async function join(...paths: string[]): Promise<string> {
  const filtered = paths.filter((p) => p.length > 0);
  if (filtered.length === 0) return ".";
  return normalizePosix(filtered.join("/"));
}

export async function resolve(...paths: string[]): Promise<string> {
  let acc = "";
  for (const p of paths) {
    if (!p) continue;
    if (p.startsWith("/")) {
      acc = p;
    } else {
      acc = acc ? `${acc}/${p}` : p;
    }
  }
  return normalizePosix(acc || "/");
}

export async function basename(path: string, ext?: string): Promise<string> {
  const clean = path.replace(/\/+$/, "");
  const idx = clean.lastIndexOf("/");
  let base = idx >= 0 ? clean.slice(idx + 1) : clean;
  if (ext && base.endsWith(ext)) {
    base = base.slice(0, -ext.length);
  }
  return base;
}

export async function dirname(path: string): Promise<string> {
  const clean = path.replace(/\/+$/, "");
  const idx = clean.lastIndexOf("/");
  if (idx < 0) return ".";
  if (idx === 0) return "/";
  return clean.slice(0, idx);
}

export async function appDataDir(): Promise<string> {
  return (await loadMeta()).dirs.appDataDir;
}

export async function appLocalDataDir(): Promise<string> {
  return (await loadMeta()).dirs.appLocalDataDir;
}

export async function documentDir(): Promise<string> {
  return (await loadMeta()).dirs.documentDir;
}

export async function homeDir(): Promise<string> {
  return (await loadMeta()).dirs.homeDir;
}

export async function tempDir(): Promise<string> {
  return (await loadMeta()).dirs.tempDir;
}

export async function appLogDir(): Promise<string> {
  return (await loadMeta()).dirs.appLogDir;
}

export async function resourceDir(): Promise<string> {
  return (await loadMeta()).dirs.resourceDir;
}

export async function resolveResource(resourcePath: string): Promise<string> {
  const root = await resourceDir();
  return resolve(root, resourcePath);
}
