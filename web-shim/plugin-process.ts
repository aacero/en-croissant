import { invoke } from "./api-core";

export async function relaunch(): Promise<void> {
  if (typeof window !== "undefined") {
    window.location.reload();
  }
}

export async function exit(_code?: number): Promise<void> {
  // In web mode, stop active backend engines/jobs instead of terminating the browser tab.
  try {
    await invoke("stop_all_engines");
  } catch {
    // ignore if backend is unreachable
  }
}
