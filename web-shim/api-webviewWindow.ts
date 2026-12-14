import { getCurrentWindow, type WebWindowHandle } from "./api-window";

export type WebviewWindow = WebWindowHandle;

export function getCurrentWebviewWindow(): WebviewWindow {
  return getCurrentWindow();
}
