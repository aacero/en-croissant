export async function attachConsole(): Promise<() => void> {
  return () => {};
}

export async function trace(message: string): Promise<void> {
  console.debug("[en-croissant]", message);
}

export async function debug(message: string): Promise<void> {
  console.debug("[en-croissant]", message);
}

export async function info(message: string): Promise<void> {
  console.info("[en-croissant]", message);
}

export async function warn(message: string): Promise<void> {
  console.warn("[en-croissant]", message);
}

export async function error(message: string): Promise<void> {
  console.error("[en-croissant]", message);
}
