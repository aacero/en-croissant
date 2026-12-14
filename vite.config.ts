/// <reference types="vitest/config" />
import { resolve } from "node:path";
import react from "@vitejs/plugin-react";
import { tanstackRouter } from "@tanstack/router-plugin/vite";
import { defineConfig } from "vite";
import * as os from "node:os";

const isDebug = !!process.env.TAURI_ENV_DEBUG;
const host = process.env.TAURI_DEV_HOST;

function webShimAliases(rootDir: string): Record<string, string> {
    const shim = (file: string) => resolve(rootDir, "web-shim", file);
    return {
        "@tauri-apps/api/app": shim("api-app.ts"),
        "@tauri-apps/api/core": shim("api-core.ts"),
        "@tauri-apps/api/event": shim("api-event.ts"),
        "@tauri-apps/api/menu": shim("api-menu.ts"),
        "@tauri-apps/api/path": shim("api-path.ts"),
        "@tauri-apps/api/webviewWindow": shim("api-webviewWindow.ts"),
        "@tauri-apps/api/window": shim("api-window.ts"),
        "@tauri-apps/plugin-cli": shim("plugin-cli.ts"),
        "@tauri-apps/plugin-deep-link": shim("plugin-deep-link.ts"),
        "@tauri-apps/plugin-dialog": shim("plugin-dialog.ts"),
        "@tauri-apps/plugin-fs": shim("plugin-fs.ts"),
        "@tauri-apps/plugin-http": shim("plugin-http.ts"),
        "@tauri-apps/plugin-log": shim("plugin-log.ts"),
        "@tauri-apps/plugin-opener": shim("plugin-opener.ts"),
        "@tauri-apps/plugin-os": shim("plugin-os.ts"),
        "@tauri-apps/plugin-process": shim("plugin-process.ts"),
        "@tauri-apps/plugin-updater": shim("plugin-updater.ts"),
    };
}

// https://vitejs.dev/config/
export default defineConfig(({ mode }) => {
    const isWeb = mode === "web";
    return {
        plugins: [
            tanstackRouter({
                target: "react",
            }),
            react({ compiler: true }),
        ],
        server: {
            port: isWeb ? 5173 : 1420,
            strictPort: !isWeb,
            host: host || false,
            hmr: host
                ? {
                      protocol: "ws",
                      host,
                      port: 1421,
                  }
                : undefined,
            proxy: isWeb
                ? {
                      "/api": {
                          target: process.env.EN_CROISSANT_WEB_API || "http://127.0.0.1:8782",
                          changeOrigin: false,
                      },
                  }
                : undefined,
            watch: {
                ignored: ["**/src-tauri/**"],
            },
        },
        build: {
            outDir: isWeb ? "dist-web" : "dist",
            minify: isDebug ? false : "esbuild",
            sourcemap: isDebug ? "inline" : false,
            target: isWeb
                ? "es2020"
                : process.env.TAURI_ENV_PLATFORM == "windows"
                  ? "chrome105"
                  : "safari13",
        },
        resolve: {
            alias: {
                "@": resolve(import.meta.dirname, "./src"),
                ...(isWeb ? webShimAliases(import.meta.dirname) : {}),
            },
        },
        test: {
            environment: "jsdom",
        },
        define: {
            "import.meta.env.VITE_PLATFORM": JSON.stringify(isWeb ? "linux" : os.platform()),
            "import.meta.env.VITE_WEB_MODE": JSON.stringify(isWeb ? "1" : ""),
        },
    };
});
