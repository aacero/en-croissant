import { loadMeta } from "./session";

export async function getVersion(): Promise<string> {
  const meta = await loadMeta();
  return meta.version;
}

export async function getTauriVersion(): Promise<string> {
  return "web-bridge";
}

export async function getName(): Promise<string> {
  return "en-croissant";
}
