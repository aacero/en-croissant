export async function relaunch(): Promise<void> {
  if (typeof window !== "undefined") {
    window.location.reload();
  }
}

export async function exit(_code?: number): Promise<void> {
  // No-op in browser mode.
}
