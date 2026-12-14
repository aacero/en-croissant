import { browseDirectory } from "./plugin-dialog";

export async function openUrl(url: string): Promise<void> {
  if (typeof window !== "undefined") {
    window.open(url, "_blank", "noopener,noreferrer");
  }
}

export async function openPath(path: string): Promise<void> {
  if (typeof document !== "undefined") {
    await browseDirectory(path);
  }
}
