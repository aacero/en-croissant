import {
  emit,
  listen,
  once,
  type EventCallback,
  type UnlistenFn,
} from "./api-event";

export interface WebWindowHandle {
  label: string;
  isFullscreen(): Promise<boolean>;
  setFullscreen(fullscreen: boolean): Promise<void>;
  setDecorations(decorations: boolean): Promise<void>;
  isMaximized(): Promise<boolean>;
  minimize(): Promise<void>;
  toggleMaximize(): Promise<void>;
  close(): Promise<void>;
  show(): Promise<void>;
  setFocus(): Promise<void>;
  onResized(cb: () => void): Promise<UnlistenFn>;
  listen<T>(event: string, handler: EventCallback<T>): Promise<UnlistenFn>;
  once<T>(event: string, handler: EventCallback<T>): Promise<UnlistenFn>;
  emit(event: string, payload?: unknown): Promise<void>;
}

const currentWindow: WebWindowHandle = {
  label: "main",
  async isFullscreen() {
    return typeof document !== "undefined" && Boolean(document.fullscreenElement);
  },
  async setFullscreen(fullscreen: boolean) {
    if (typeof document === "undefined") return;
    try {
      if (fullscreen && !document.fullscreenElement) {
        await document.documentElement.requestFullscreen();
      } else if (!fullscreen && document.fullscreenElement) {
        await document.exitFullscreen();
      }
    } catch {
      // Browser may require a user gesture; ignore gracefully.
    }
  },
  async setDecorations() {},
  async isMaximized() {
    return false;
  },
  async minimize() {},
  async toggleMaximize() {},
  async close() {},
  async show() {},
  async setFocus() {},
  async onResized(cb: () => void) {
    if (typeof window === "undefined") return () => {};
    window.addEventListener("resize", cb);
    return () => window.removeEventListener("resize", cb);
  },
  listen,
  once,
  emit,
};

export function getCurrentWindow(): WebWindowHandle {
  return currentWindow;
}
