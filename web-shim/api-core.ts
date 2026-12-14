import { apiFetch, appendTokenToUrl } from "./session";

function serializeArgs(args?: Record<string, unknown>): string {
  return JSON.stringify(args ?? {}, (_key, value) =>
    typeof value === "bigint" ? Number(value) : value,
  );
}

export async function invoke<T = unknown>(
  cmd: string,
  args?: Record<string, unknown>,
): Promise<T> {
  const res = await apiFetch(`/api/invoke/${encodeURIComponent(cmd)}`, {
    method: "POST",
    headers: { "Content-Type": "application/json" },
    body: serializeArgs(args),
  });

  if (!res.ok) {
    let message = `Command ${cmd} failed (${res.status})`;
    try {
      const data = (await res.json()) as { error?: string };
      if (typeof data?.error === "string") {
        message = data.error;
      }
    } catch {
      try {
        const text = await res.text();
        if (text) message = text;
      } catch {
        // keep default message
      }
    }
    // Match Tauri IPC rejection semantics: tauri-specta wrappers treat plain
    // string rejections as `{ status: "error", error }` and re-throw Error instances.
    throw message;
  }

  return (await res.json()) as T;
}

export function convertFileSrc(filePath: string, _protocol?: string): string {
  if (
    filePath.startsWith("http://") ||
    filePath.startsWith("https://") ||
    filePath.startsWith("blob:") ||
    filePath.startsWith("data:")
  ) {
    return filePath;
  }
  return appendTokenToUrl(`/api/asset?path=${encodeURIComponent(filePath)}`);
}

export class Channel<T = unknown> {
  onmessage: (response: T) => void = () => {};
  toJSON(): string {
    return "__CHANNEL__:web";
  }
}

export function isTauri(): boolean {
  return false;
}
