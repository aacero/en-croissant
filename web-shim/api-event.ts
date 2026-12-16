import { appendTokenToUrl } from "./session";

export interface Event<T> {
  event: string;
  id: number;
  payload: T;
}

export type EventCallback<T> = (event: Event<T>) => void;
export type UnlistenFn = () => void;

export const TauriEvent = {
  WINDOW_RESIZED: "tauri://resize",
  WINDOW_MOVED: "tauri://move",
  WINDOW_CLOSE_REQUESTED: "tauri://close-requested",
  WINDOW_DESTROYED: "tauri://destroyed",
  WINDOW_FOCUS: "tauri://focus",
  WINDOW_BLUR: "tauri://blur",
  WINDOW_SCALE_FACTOR_CHANGED: "tauri://scale-change",
  WINDOW_THEME_CHANGED: "tauri://theme-changed",
  DRAG_ENTER: "tauri://drag-enter",
  DRAG_OVER: "tauri://drag-over",
  DRAG_DROP: "tauri://drag-drop",
  DRAG_LEAVE: "tauri://drag-leave",
} as const;

let eventSeq = 0;
let source: EventSource | null = null;
let pageLifecycleBound = false;
const listeners = new Map<string, Set<EventCallback<unknown>>>();
const boundEvents = new Set<string>();

function closeEventSource() {
  if (source) {
    source.close();
    source = null;
    boundEvents.clear();
  }
}

function bindPageLifecycle() {
  if (pageLifecycleBound || typeof window === "undefined") return;
  pageLifecycleBound = true;
  // Close SSE cleanly on tab close / navigation so the server detects the
  // disconnect immediately and reaps orphaned UCI engines after its grace period.
  window.addEventListener("pagehide", () => {
    closeEventSource();
  });
  window.addEventListener("pageshow", (ev) => {
    if (ev.persisted && listeners.size > 0) {
      ensureEventSource();
    }
  });
}

function dispatch(eventName: string, payload: unknown) {
  const callbacks = listeners.get(eventName);
  if (!callbacks || callbacks.size === 0) return;
  const ev: Event<unknown> = {
    event: eventName,
    id: ++eventSeq,
    payload,
  };
  for (const cb of [...callbacks]) {
    try {
      cb(ev);
    } catch (err) {
      console.error(`[web-shim] event handler error for ${eventName}:`, err);
    }
  }
}

function bindEventToSource(es: EventSource, eventName: string) {
  if (boundEvents.has(eventName)) return;
  boundEvents.add(eventName);
  es.addEventListener(eventName, (raw) => {
    const msg = raw as MessageEvent<string>;
    let parsed: unknown = msg.data;
    try {
      parsed = JSON.parse(msg.data);
    } catch {
      // keep raw string
    }
    dispatch(eventName, parsed);
  });
}

function ensureEventSource(): EventSource | null {
  if (typeof window === "undefined" || typeof EventSource === "undefined") {
    return null;
  }
  if (!source) {
    bindPageLifecycle();
    source = new EventSource(appendTokenToUrl("/api/events"));
    source.addEventListener("web-open-url", (raw) => {
      try {
        const url = JSON.parse((raw as MessageEvent<string>).data);
        if (typeof url === "string") {
          window.open(url, "_blank", "noopener,noreferrer");
        }
      } catch {
        // ignore malformed payload
      }
    });
    for (const name of listeners.keys()) {
      bindEventToSource(source, name);
    }
  }
  return source;
}

export async function listen<T>(
  event: string,
  handler: EventCallback<T>,
): Promise<UnlistenFn> {
  let set = listeners.get(event);
  if (!set) {
    set = new Set();
    listeners.set(event, set);
  }
  const cb = handler as EventCallback<unknown>;
  set.add(cb);

  const es = ensureEventSource();
  if (es) {
    bindEventToSource(es, event);
  }

  return () => {
    listeners.get(event)?.delete(cb);
  };
}

export async function once<T>(
  event: string,
  handler: EventCallback<T>,
): Promise<UnlistenFn> {
  let unlisten: UnlistenFn = () => {};
  unlisten = await listen<T>(event, (ev) => {
    unlisten();
    handler(ev);
  });
  return unlisten;
}

export async function emit(event: string, payload?: unknown): Promise<void> {
  dispatch(event, payload);
}

export async function emitTo(
  _target: string,
  event: string,
  payload?: unknown,
): Promise<void> {
  dispatch(event, payload);
}
