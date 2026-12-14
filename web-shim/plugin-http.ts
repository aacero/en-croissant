import { apiFetch } from "./session";

function normalizeHeaders(headers?: HeadersInit): Record<string, string> {
  const out: Record<string, string> = {};
  if (!headers) return out;
  if (headers instanceof Headers) {
    headers.forEach((v, k) => {
      out[k] = v;
    });
  } else if (Array.isArray(headers)) {
    for (const [k, v] of headers) {
      out[k] = v;
    }
  } else {
    for (const [k, v] of Object.entries(headers)) {
      if (v !== undefined) out[k] = String(v);
    }
  }
  return out;
}

export async function fetch(
  input: string | URL | Request,
  init?: RequestInit,
): Promise<Response> {
  const url =
    typeof input === "string"
      ? input
      : input instanceof URL
        ? input.toString()
        : input.url;

  const method = (init?.method ?? "GET").toUpperCase();
  const headers = normalizeHeaders(init?.headers);
  let body: string | undefined;
  if (typeof init?.body === "string") {
    body = init.body;
  }

  const proxyRes = await apiFetch("/api/http", {
    method: "POST",
    headers: { "Content-Type": "application/json" },
    body: JSON.stringify({ url, method, headers, body }),
  });

  if (!proxyRes.ok) {
    let msg = `HTTP proxy failed (${proxyRes.status})`;
    try {
      const err = (await proxyRes.json()) as { error?: string };
      if (err?.error) msg = err.error;
    } catch {
      // ignore
    }
    throw new Error(msg);
  }

  const data = (await proxyRes.json()) as {
    status: number;
    headers: Record<string, string>;
    body: string;
  };

  // Strip hop-by-hop / encoding headers since the body is already decoded UTF-8 text.
  const respHeaders = new Headers();
  for (const [k, v] of Object.entries(data.headers ?? {})) {
    const lower = k.toLowerCase();
    if (
      lower === "content-encoding" ||
      lower === "content-length" ||
      lower === "transfer-encoding"
    ) {
      continue;
    }
    respHeaders.set(k, v);
  }

  return new Response(data.body, {
    status: data.status,
    headers: respHeaders,
  });
}
