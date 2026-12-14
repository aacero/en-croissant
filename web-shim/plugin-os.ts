import { getCachedMeta, loadMeta } from "./session";

export type Platform =
  | "linux"
  | "macos"
  | "ios"
  | "freebsd"
  | "dragonfly"
  | "netbsd"
  | "openbsd"
  | "solaris"
  | "android"
  | "windows";

export function platform(): Platform {
  return (getCachedMeta()?.platform ?? "linux") as Platform;
}

export async function type(): Promise<string> {
  return (await loadMeta()).osType;
}

export async function arch(): Promise<string> {
  return (await loadMeta()).arch;
}

export async function version(): Promise<string> {
  return (await loadMeta()).osVersion;
}
