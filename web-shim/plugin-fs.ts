import { BaseDirectory } from "./api-path";
import { apiFetch } from "./session";

export { BaseDirectory };

export interface DirEntry {
  name: string;
  isDirectory: boolean;
  isFile: boolean;
  isSymlink: boolean;
}

export interface FileInfo {
  isFile: boolean;
  isDirectory: boolean;
  isSymlink: boolean;
  size: number;
  mtime: Date | null;
}

export interface BaseDirOptions {
  baseDir?: BaseDirectory;
}

export interface MkdirOptions extends BaseDirOptions {
  recursive?: boolean;
}

export interface RemoveOptions extends BaseDirOptions {
  recursive?: boolean;
}

export interface CopyFileOptions {
  fromPathBaseDir?: BaseDirectory;
  toPathBaseDir?: BaseDirectory;
}

export interface RenameOptions {
  oldPathBaseDir?: BaseDirectory;
  newPathBaseDir?: BaseDirectory;
}

function mapBaseDir(baseDir?: BaseDirectory): string | undefined {
  if (baseDir === undefined) return undefined;
  switch (baseDir) {
    case BaseDirectory.Resource:
      return "resource";
    case BaseDirectory.Document:
      return "document";
    case BaseDirectory.Temp:
      return "temp";
    default:
      return "appData";
  }
}

function qs(path: string, baseDir?: BaseDirectory): string {
  const params = new URLSearchParams({ path });
  const mapped = mapBaseDir(baseDir);
  if (mapped) params.set("baseDir", mapped);
  return params.toString();
}

async function assertOk(res: Response, action: string): Promise<void> {
  if (res.ok) return;
  let detail = `${action} failed (${res.status})`;
  try {
    const json = (await res.json()) as { error?: string };
    if (json?.error) detail = json.error;
  } catch {
    // ignore parse failure
  }
  throw new Error(detail);
}

export async function readFile(
  path: string,
  options?: BaseDirOptions,
): Promise<Uint8Array> {
  const res = await apiFetch(`/api/fs/read?${qs(path, options?.baseDir)}`);
  await assertOk(res, `readFile(${path})`);
  return new Uint8Array(await res.arrayBuffer());
}

export async function readTextFile(
  path: string,
  options?: BaseDirOptions,
): Promise<string> {
  const res = await apiFetch(`/api/fs/read?${qs(path, options?.baseDir)}`);
  await assertOk(res, `readTextFile(${path})`);
  return await res.text();
}

export async function writeFile(
  path: string,
  data: Uint8Array | ArrayBuffer,
  options?: BaseDirOptions,
): Promise<void> {
  const body = data instanceof Uint8Array ? data : new Uint8Array(data);
  const res = await apiFetch(`/api/fs/write?${qs(path, options?.baseDir)}`, {
    method: "POST",
    headers: { "Content-Type": "application/octet-stream" },
    body: body as BodyInit,
  });
  await assertOk(res, `writeFile(${path})`);
}

export async function writeTextFile(
  path: string,
  data: string,
  options?: BaseDirOptions,
): Promise<void> {
  const res = await apiFetch(`/api/fs/write?${qs(path, options?.baseDir)}`, {
    method: "POST",
    headers: { "Content-Type": "text/plain; charset=utf-8" },
    body: data,
  });
  await assertOk(res, `writeTextFile(${path})`);
}

export async function readDir(
  path: string,
  options?: BaseDirOptions,
): Promise<DirEntry[]> {
  const res = await apiFetch(`/api/fs/readdir?${qs(path, options?.baseDir)}`);
  await assertOk(res, `readDir(${path})`);
  return (await res.json()) as DirEntry[];
}

export async function exists(
  path: string,
  options?: BaseDirOptions,
): Promise<boolean> {
  const res = await apiFetch(`/api/fs/exists?${qs(path, options?.baseDir)}`);
  if (!res.ok) return false;
  const data = (await res.json()) as { exists?: boolean };
  return Boolean(data.exists);
}

export async function mkdir(
  path: string,
  options?: MkdirOptions,
): Promise<void> {
  const res = await apiFetch("/api/fs/mkdir", {
    method: "POST",
    headers: { "Content-Type": "application/json" },
    body: JSON.stringify({
      path,
      baseDir: mapBaseDir(options?.baseDir),
      recursive: Boolean(options?.recursive),
    }),
  });
  await assertOk(res, `mkdir(${path})`);
}

export async function remove(
  path: string,
  options?: RemoveOptions,
): Promise<void> {
  const res = await apiFetch("/api/fs/remove", {
    method: "POST",
    headers: { "Content-Type": "application/json" },
    body: JSON.stringify({
      path,
      baseDir: mapBaseDir(options?.baseDir),
      recursive: Boolean(options?.recursive),
    }),
  });
  await assertOk(res, `remove(${path})`);
}

export async function rename(
  oldPath: string,
  newPath: string,
  options?: RenameOptions,
): Promise<void> {
  const res = await apiFetch("/api/fs/rename", {
    method: "POST",
    headers: { "Content-Type": "application/json" },
    body: JSON.stringify({
      from: oldPath,
      to: newPath,
      fromBaseDir: mapBaseDir(options?.oldPathBaseDir),
      toBaseDir: mapBaseDir(options?.newPathBaseDir),
    }),
  });
  await assertOk(res, `rename(${oldPath} -> ${newPath})`);
}

export async function copyFile(
  fromPath: string,
  toPath: string,
  options?: CopyFileOptions,
): Promise<void> {
  const res = await apiFetch("/api/fs/copy", {
    method: "POST",
    headers: { "Content-Type": "application/json" },
    body: JSON.stringify({
      from: fromPath,
      to: toPath,
      fromBaseDir: mapBaseDir(options?.fromPathBaseDir),
      toBaseDir: mapBaseDir(options?.toPathBaseDir),
    }),
  });
  await assertOk(res, `copyFile(${fromPath} -> ${toPath})`);
}

export async function stat(
  path: string,
  options?: BaseDirOptions,
): Promise<FileInfo> {
  const res = await apiFetch(`/api/fs/stat?${qs(path, options?.baseDir)}`);
  await assertOk(res, `stat(${path})`);
  const dto = (await res.json()) as {
    isFile: boolean;
    isDirectory: boolean;
    isSymlink: boolean;
    size: number;
    mtime: number | null;
  };
  return {
    isFile: dto.isFile,
    isDirectory: dto.isDirectory,
    isSymlink: dto.isSymlink,
    size: dto.size,
    mtime: dto.mtime != null ? new Date(dto.mtime) : null,
  };
}
