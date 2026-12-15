import { appendTokenToUrl, loadMeta } from "./session";
import { readDir, writeFile, type DirEntry } from "./plugin-fs";

export interface DialogFilter {
    name: string;
    extensions: string[];
}

export interface OpenDialogOptions {
    title?: string;
    defaultPath?: string;
    directory?: boolean;
    multiple?: boolean;
    filters?: DialogFilter[];
}

export interface SaveDialogOptions {
    title?: string;
    defaultPath?: string;
    filters?: DialogFilter[];
}

export interface MessageDialogOptions {
    title?: string;
    kind?: "info" | "warning" | "error";
    okLabel?: string;
    cancelLabel?: string;
}

function el<K extends keyof HTMLElementTagNameMap>(
    tag: K,
    styles?: Partial<CSSStyleDeclaration>,
    text?: string,
): HTMLElementTagNameMap[K] {
    const node = document.createElement(tag);
    if (styles) Object.assign(node.style, styles);
    if (text !== undefined) node.textContent = text;
    return node;
}

function createOverlay(): HTMLDivElement {
    const overlay = el("div", {
        position: "fixed",
        inset: "0",
        zIndex: "99999",
        backgroundColor: "rgba(0, 0, 0, 0.6)",
        backdropFilter: "blur(2px)",
        display: "flex",
        alignItems: "center",
        justifyContent: "center",
        padding: "16px",
        fontFamily: "var(--mantine-font-family, system-ui, -apple-system, sans-serif)",
        color: "var(--mantine-color-text, #e9ecef)",
    });
    return overlay;
}

function createCard(maxWidth: string): HTMLDivElement {
    return el("div", {
        width: "100%",
        maxWidth,
        maxHeight: "85vh",
        display: "flex",
        flexDirection: "column",
        backgroundColor: "var(--mantine-color-body, #1a1b1e)",
        border: "1px solid var(--mantine-color-default-border, #373a40)",
        borderRadius: "8px",
        boxShadow: "0 16px 48px rgba(0,0,0,0.45)",
        overflow: "hidden",
    });
}

function createButton(
    label: string,
    variant: "primary" | "default" | "subtle" = "default",
): HTMLButtonElement {
    const bg =
        variant === "primary"
            ? "var(--mantine-primary-color-filled, #228be6)"
            : variant === "subtle"
              ? "transparent"
              : "var(--mantine-color-default, #25262b)";
    const color = variant === "primary" ? "#ffffff" : "var(--mantine-color-text, #e9ecef)";
    const border =
        variant === "subtle"
            ? "1px solid transparent"
            : "1px solid var(--mantine-color-default-border, #373a40)";
    return el(
        "button",
        {
            backgroundColor: bg,
            color,
            border,
            borderRadius: "6px",
            padding: "6px 12px",
            fontSize: "13px",
            fontWeight: "500",
            cursor: "pointer",
            whiteSpace: "nowrap",
        },
        label,
    );
}

function matchesFilters(name: string, filters?: DialogFilter[]): boolean {
    if (!filters || filters.length === 0) return true;
    const lower = name.toLowerCase();
    for (const f of filters) {
        for (const ext of f.extensions) {
            if (ext === "*" || lower.endsWith(`.${ext.toLowerCase()}`)) {
                return true;
            }
        }
    }
    return false;
}

function joinPath(dir: string, name: string): string {
    return `${dir.replace(/\/+$/, "")}/${name.replace(/^\/+/, "")}`;
}

function parentPath(p: string): string {
    const clean = p.replace(/\/+$/, "");
    const idx = clean.lastIndexOf("/");
    return idx <= 0 ? "/" : clean.slice(0, idx);
}

export async function ask(msg: string, options?: string | MessageDialogOptions): Promise<boolean> {
    const opts = typeof options === "string" ? { title: options } : (options ?? {});
    return new Promise<boolean>((resolve) => {
        const overlay = createOverlay();
        const card = createCard("420px");

        const header = el(
            "div",
            {
                padding: "14px 16px",
                fontWeight: "600",
                fontSize: "15px",
                borderBottom: "1px solid var(--mantine-color-default-border, #373a40)",
            },
            opts.title ?? "Confirm",
        );

        const body = el(
            "div",
            {
                padding: "16px",
                fontSize: "14px",
                lineHeight: "1.5",
                whiteSpace: "pre-wrap",
            },
            msg,
        );

        const footer = el("div", {
            padding: "12px 16px",
            display: "flex",
            justifyContent: "flex-end",
            gap: "8px",
            borderTop: "1px solid var(--mantine-color-default-border, #373a40)",
        });

        const close = (val: boolean) => {
            document.removeEventListener("keydown", onKey);
            overlay.remove();
            resolve(val);
        };
        const onKey = (e: KeyboardEvent) => {
            if (e.key === "Escape") close(false);
            if (e.key === "Enter") close(true);
        };
        document.addEventListener("keydown", onKey);

        const cancelBtn = createButton(opts.cancelLabel ?? "Cancel", "default");
        cancelBtn.onclick = () => close(false);
        const okBtn = createButton(opts.okLabel ?? "OK", "primary");
        okBtn.onclick = () => close(true);

        footer.append(cancelBtn, okBtn);
        card.append(header, body, footer);
        overlay.append(card);
        document.body.append(overlay);
        okBtn.focus();
    });
}

export async function message(msg: string, options?: string | MessageDialogOptions): Promise<void> {
    const opts = typeof options === "string" ? { title: options } : (options ?? {});
    await new Promise<void>((resolve) => {
        const overlay = createOverlay();
        const card = createCard("420px");

        const header = el(
            "div",
            {
                padding: "14px 16px",
                fontWeight: "600",
                fontSize: "15px",
                borderBottom: "1px solid var(--mantine-color-default-border, #373a40)",
            },
            opts.title ?? "Message",
        );
        const body = el(
            "div",
            {
                padding: "16px",
                fontSize: "14px",
                lineHeight: "1.5",
                whiteSpace: "pre-wrap",
            },
            msg,
        );
        const footer = el("div", {
            padding: "12px 16px",
            display: "flex",
            justifyContent: "flex-end",
            borderTop: "1px solid var(--mantine-color-default-border, #373a40)",
        });

        const close = () => {
            document.removeEventListener("keydown", onKey);
            overlay.remove();
            resolve();
        };
        const onKey = (e: KeyboardEvent) => {
            if (e.key === "Escape" || e.key === "Enter") close();
        };
        document.addEventListener("keydown", onKey);

        const okBtn = createButton(opts.okLabel ?? "OK", "primary");
        okBtn.onclick = close;
        footer.append(okBtn);
        card.append(header, body, footer);
        overlay.append(card);
        document.body.append(overlay);
        okBtn.focus();
    });
}

export async function open(options?: OpenDialogOptions): Promise<string | string[] | null> {
    return showFileBrowserModal({
        mode: options?.directory ? "directory" : "open",
        title: options?.title ?? (options?.directory ? "Select Folder" : "Select File"),
        defaultPath: options?.defaultPath,
        multiple: Boolean(options?.multiple),
        filters: options?.filters,
    });
}

export async function save(options?: SaveDialogOptions): Promise<string | null> {
    const res = await showFileBrowserModal({
        mode: "save",
        title: options?.title ?? "Save File",
        defaultPath: options?.defaultPath,
        multiple: false,
        filters: options?.filters,
    });
    return typeof res === "string" ? res : null;
}

export async function browseDirectory(initialPath: string): Promise<void> {
    await showFileBrowserModal({
        mode: "browse",
        title: "Server Files",
        defaultPath: initialPath,
        multiple: false,
    });
}

async function showFileBrowserModal(opts: {
    mode: "open" | "directory" | "save" | "browse";
    title: string;
    defaultPath?: string;
    multiple: boolean;
    filters?: DialogFilter[];
}): Promise<string | string[] | null> {
    const meta = await loadMeta();
    const roots: { label: string; path: string }[] = [
        { label: "Data", path: meta.dirs.appDataDir },
        { label: "Databases", path: joinPath(meta.dirs.appDataDir, "db") },
        { label: "Engines", path: joinPath(meta.dirs.appDataDir, "engines") },
        { label: "Puzzles", path: joinPath(meta.dirs.appDataDir, "puzzles") },
        { label: "Documents", path: meta.dirs.docsRoot },
    ];

    const sandboxRoots = [meta.dirs.appDataDir, meta.dirs.docsRoot, meta.dirs.resourceDir]
        .filter(Boolean)
        .map((p) => p.replace(/\/+$/, ""));

    const canGoUp = (dir: string): boolean => {
        const clean = dir.replace(/\/+$/, "");
        const parent = parentPath(clean);
        if (parent === clean) return false;
        return sandboxRoots.some((root) => parent === root || parent.startsWith(`${root}/`));
    };

    let currentDir = meta.dirs.appDataDir;
    let initialFilename = "";

    if (opts.defaultPath) {
        if (opts.mode === "save") {
            if (opts.defaultPath.startsWith("/")) {
                const lastSlash = opts.defaultPath.lastIndexOf("/");
                const maybeName = opts.defaultPath.slice(lastSlash + 1);
                if (maybeName.includes(".")) {
                    currentDir = opts.defaultPath.slice(0, lastSlash) || meta.dirs.appDataDir;
                    initialFilename = maybeName;
                } else {
                    currentDir = opts.defaultPath;
                }
            } else {
                initialFilename = opts.defaultPath;
            }
        } else if (opts.defaultPath.startsWith("/")) {
            currentDir = opts.defaultPath;
        }
    }

    return new Promise<string | string[] | null>((resolve) => {
        const overlay = createOverlay();
        const card = createCard("640px");

        const header = el("div", {
            padding: "12px 16px",
            display: "flex",
            alignItems: "center",
            justifyContent: "space-between",
            borderBottom: "1px solid var(--mantine-color-default-border, #373a40)",
        });
        header.append(el("span", { fontWeight: "600", fontSize: "15px" }, opts.title));

        const closeX = createButton("✕", "subtle");
        header.append(closeX);

        // Quick root navigation bar
        const rootsBar = el("div", {
            padding: "8px 16px",
            display: "flex",
            flexWrap: "wrap",
            gap: "6px",
            borderBottom: "1px solid var(--mantine-color-default-border, #373a40)",
        });

        // Current path + Up + Upload bar
        const navBar = el("div", {
            padding: "8px 16px",
            display: "flex",
            alignItems: "center",
            gap: "8px",
            borderBottom: "1px solid var(--mantine-color-default-border, #373a40)",
        });
        const upBtn = createButton("↑ Up", "default");
        const pathLabel = el("div", {
            flex: "1",
            fontSize: "12px",
            fontFamily: "monospace",
            overflow: "hidden",
            textOverflow: "ellipsis",
            whiteSpace: "nowrap",
            opacity: "0.85",
        });

        const uploadInput = el("input") as HTMLInputElement;
        uploadInput.type = "file";
        uploadInput.multiple = opts.multiple;
        uploadInput.style.display = "none";
        if (opts.filters && opts.filters.length > 0) {
            const exts = opts.filters
                .flatMap((f) => f.extensions)
                .filter((e) => e !== "*")
                .map((e) => `.${e}`);
            if (exts.length > 0) uploadInput.accept = exts.join(",");
        }

        const uploadBtn = createButton("Upload…", "default");
        if (meta.readOnly || opts.mode === "directory" || opts.mode === "save") {
            uploadBtn.style.display = "none";
        }

        navBar.append(upBtn, pathLabel, uploadBtn, uploadInput);

        // File listing
        const listEl = el("div", {
            flex: "1",
            minHeight: "240px",
            maxHeight: "420px",
            overflowY: "auto",
            padding: "6px 8px",
        });

        // Optional filename input for save mode
        let filenameInput: HTMLInputElement | null = null;
        let saveBar: HTMLDivElement | null = null;
        if (opts.mode === "save") {
            saveBar = el("div", {
                padding: "8px 16px",
                display: "flex",
                alignItems: "center",
                gap: "8px",
                borderTop: "1px solid var(--mantine-color-default-border, #373a40)",
            });
            saveBar.append(el("span", { fontSize: "13px" }, "Filename:"));
            filenameInput = el("input", {
                flex: "1",
                backgroundColor: "var(--mantine-color-default, #25262b)",
                color: "var(--mantine-color-text, #e9ecef)",
                border: "1px solid var(--mantine-color-default-border, #373a40)",
                borderRadius: "6px",
                padding: "6px 10px",
                fontSize: "13px",
            }) as HTMLInputElement;
            filenameInput.value = initialFilename;
            filenameInput.placeholder = opts.filters?.[0]?.extensions?.[0]
                ? `export.${opts.filters[0].extensions[0]}`
                : "filename";
            saveBar.append(filenameInput);
        }

        const statusLine = el("div", {
            padding: "4px 16px",
            fontSize: "12px",
            color: "#ff8787",
            minHeight: "18px",
        });

        const footer = el("div", {
            padding: "10px 16px",
            display: "flex",
            justifyContent: "flex-end",
            alignItems: "center",
            gap: "8px",
            borderTop: "1px solid var(--mantine-color-default-border, #373a40)",
        });

        const cancelBtn = createButton(opts.mode === "browse" ? "Close" : "Cancel", "default");
        const confirmBtn = createButton(
            opts.mode === "directory"
                ? "Select Folder"
                : opts.mode === "save"
                  ? "Save Here"
                  : "Open",
            "primary",
        );
        if (opts.mode === "browse") {
            confirmBtn.style.display = "none";
        }
        footer.append(cancelBtn, confirmBtn);

        const selected = new Set<string>();

        const finish = (val: string | string[] | null) => {
            document.removeEventListener("keydown", onKey);
            overlay.remove();
            resolve(val);
        };

        const onKey = (e: KeyboardEvent) => {
            if (e.key === "Escape") finish(null);
        };
        document.addEventListener("keydown", onKey);
        closeX.onclick = () => finish(null);
        cancelBtn.onclick = () => finish(null);

        const confirmSelection = () => {
            if (opts.mode === "directory") {
                const list = [...selected];
                if (list.length > 0) {
                    finish(opts.multiple ? list : list[0]);
                } else {
                    finish(opts.multiple ? [currentDir] : currentDir);
                }
                return;
            }
            if (opts.mode === "save") {
                let name = filenameInput?.value.trim() ?? "";
                if (!name) {
                    statusLine.textContent = "Please enter a filename.";
                    return;
                }
                const defaultExt = opts.filters?.[0]?.extensions?.[0];
                if (defaultExt && defaultExt !== "*" && !name.includes(".")) {
                    name = `${name}.${defaultExt}`;
                }
                finish(joinPath(currentDir, name));
                return;
            }
            const list = [...selected];
            if (list.length === 0) {
                statusLine.textContent = "Select a file or upload one from your device.";
                return;
            }
            finish(opts.multiple ? list : list[0]);
        };

        confirmBtn.onclick = confirmSelection;
        if (filenameInput) {
            filenameInput.onkeydown = (e) => {
                if (e.key === "Enter") confirmSelection();
            };
        }

        const updateUpButton = () => {
            const allowed = canGoUp(currentDir);
            upBtn.disabled = !allowed;
            upBtn.style.opacity = allowed ? "1" : "0.4";
            upBtn.style.cursor = allowed ? "pointer" : "not-allowed";
            upBtn.title = allowed
                ? "Go to parent folder"
                : "At allowed directory root — use the quick links above to switch roots";
        };

        const loadDirectory = async (dir: string) => {
            statusLine.textContent = "";
            try {
                const entries = await readDir(dir);
                currentDir = dir;
                pathLabel.textContent = currentDir;
                updateUpButton();
                selected.clear();
                renderEntries(entries);
            } catch (err) {
                statusLine.textContent = err instanceof Error ? err.message : String(err);
            }
        };

        const renderEntries = (entries: DirEntry[]) => {
            listEl.innerHTML = "";
            const sorted = [...entries].sort((a, b) => {
                if (a.isDirectory !== b.isDirectory) return a.isDirectory ? -1 : 1;
                return a.name.localeCompare(b.name);
            });

            const visible = sorted.filter((entry) => {
                if (entry.isDirectory) return true;
                if (opts.mode === "directory") return false;
                return matchesFilters(entry.name, opts.filters);
            });

            if (visible.length === 0) {
                listEl.append(
                    el(
                        "div",
                        { padding: "24px", textAlign: "center", opacity: "0.6", fontSize: "13px" },
                        "Empty folder",
                    ),
                );
                return;
            }

            for (const entry of visible) {
                const fullPath = joinPath(currentDir, entry.name);
                const row = el("div", {
                    display: "flex",
                    alignItems: "center",
                    justifyContent: "space-between",
                    padding: "6px 10px",
                    borderRadius: "6px",
                    cursor: "pointer",
                    fontSize: "13px",
                    userSelect: "none",
                });

                const updateRowHighlight = () => {
                    row.style.backgroundColor = selected.has(fullPath)
                        ? "rgba(34, 139, 230, 0.25)"
                        : "transparent";
                };

                const left = el(
                    "span",
                    { overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" },
                    `${entry.isDirectory ? "📁 " : "📄 "}${entry.name}`,
                );
                row.append(left);

                if (entry.isFile && (opts.mode === "browse" || opts.mode === "open")) {
                    const dl = el(
                        "a",
                        {
                            fontSize: "12px",
                            color: "var(--mantine-primary-color-filled, #4dabf7)",
                            textDecoration: "none",
                            padding: "2px 6px",
                        },
                        "Download",
                    ) as HTMLAnchorElement;
                    dl.href = appendTokenToUrl(`/api/asset?path=${encodeURIComponent(fullPath)}`);
                    dl.download = entry.name;
                    dl.onclick = (e) => e.stopPropagation();
                    row.append(dl);
                }

                row.onclick = () => {
                    if (entry.isDirectory) {
                        if (opts.mode === "directory") {
                            const wasSelected = selected.has(fullPath);
                            if (!opts.multiple) {
                                selected.clear();
                                for (const child of Array.from(listEl.children)) {
                                    (child as HTMLElement).style.backgroundColor = "transparent";
                                }
                            }
                            if (wasSelected) selected.delete(fullPath);
                            else selected.add(fullPath);
                            updateRowHighlight();
                        } else {
                            void loadDirectory(fullPath);
                        }
                    } else {
                        const wasSelected = selected.has(fullPath);
                        if (!opts.multiple) {
                            selected.clear();
                            for (const child of Array.from(listEl.children)) {
                                (child as HTMLElement).style.backgroundColor = "transparent";
                            }
                        }
                        if (wasSelected) {
                            selected.delete(fullPath);
                            if (
                                opts.mode === "save" &&
                                filenameInput &&
                                filenameInput.value === entry.name
                            ) {
                                filenameInput.value = "";
                            }
                        } else {
                            selected.add(fullPath);
                            if (opts.mode === "save" && filenameInput) {
                                filenameInput.value = entry.name;
                            }
                        }
                        updateRowHighlight();
                    }
                };

                row.ondblclick = () => {
                    if (entry.isDirectory) {
                        void loadDirectory(fullPath);
                    } else if (opts.mode === "open") {
                        finish(opts.multiple ? [fullPath] : fullPath);
                    } else if (opts.mode === "save" && filenameInput) {
                        filenameInput.value = entry.name;
                        confirmSelection();
                    }
                };

                listEl.append(row);
            }
        };

        for (const r of roots) {
            const btn = createButton(r.label, "default");
            btn.style.padding = "4px 10px";
            btn.style.fontSize = "12px";
            btn.onclick = () => void loadDirectory(r.path);
            rootsBar.append(btn);
        }

        upBtn.onclick = () => {
            if (!canGoUp(currentDir)) return;
            const parent = parentPath(currentDir);
            if (parent !== currentDir) {
                void loadDirectory(parent);
            }
        };

        uploadBtn.onclick = () => uploadInput.click();
        uploadInput.onchange = async () => {
            const files = Array.from(uploadInput.files ?? []);
            if (files.length === 0) return;
            statusLine.textContent = `Uploading ${files.length} file(s)…`;
            try {
                const uploadedPaths: string[] = [];
                for (const f of files) {
                    const dest = joinPath(currentDir, f.name);
                    const buf = await f.arrayBuffer();
                    await writeFile(dest, new Uint8Array(buf));
                    uploadedPaths.push(dest);
                }
                if (opts.mode === "open") {
                    finish(opts.multiple ? uploadedPaths : uploadedPaths[0]);
                } else {
                    await loadDirectory(currentDir);
                }
            } catch (err) {
                statusLine.textContent = err instanceof Error ? err.message : String(err);
            }
        };

        card.append(header, rootsBar, navBar, listEl);
        if (saveBar) card.append(saveBar);
        card.append(statusLine, footer);
        overlay.append(card);
        document.body.append(overlay);

        void loadDirectory(currentDir).catch(() => loadDirectory(meta.dirs.appDataDir));
    });
}
