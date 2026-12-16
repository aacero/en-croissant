import type { MosaicNode } from "react-mosaic-component";

export type BoardViewId = "left" | "topRight" | "bottomRight";

export type BoardLayoutPreset = "auto" | "split" | "tabbed" | "stacked";

export type ResolvedBoardLayout = "split" | "tabbed" | "stacked";

export interface WindowsState {
    currentNode: MosaicNode<BoardViewId> | null;
}

/** Minimum container width for side-by-side Board + Tabs on landscape screens. */
export const STACKED_MIN_LANDSCAPE_WIDTH = 600;
/** Portrait/square container widths below this switch Auto to vertical 1-column stacked mode. */
export const STACKED_MAX_WIDTH = 850;
/** Tall portrait tablets (height > width * 1.15) up to this width also stack vertically. */
export const STACKED_PORTRAIT_MAX_WIDTH = 1100;

/**
 * Container widths below this (or heights below TABBED_MAX_HEIGHT) switch Auto
 * to 2-column Board + Tabs mode so landscape tablets and small laptops get a
 * full-height tabbed panel instead of a vertically split right column.
 */
export const TABBED_MAX_WIDTH = 1260;
export const TABBED_MAX_HEIGHT = 760;

export const DEFAULT_SPLIT_NODE: MosaicNode<BoardViewId> = {
    direction: "row",
    first: "left",
    second: {
        direction: "column",
        first: "topRight",
        second: "bottomRight",
    },
};

export const DEFAULT_TABBED_NODE: MosaicNode<BoardViewId> = {
    direction: "row",
    first: "left",
    second: "topRight",
    splitPercentage: 52,
};

export const DEFAULT_STACKED_NODE: MosaicNode<BoardViewId> = {
    direction: "column",
    first: "left",
    second: "topRight",
    splitPercentage: 50,
};

export function parseBoardLayoutPreset(value: unknown): BoardLayoutPreset {
    if (value === "auto" || value === "split" || value === "tabbed" || value === "stacked") {
        return value;
    }
    return "auto";
}

export function resolveBoardLayout(
    preset: BoardLayoutPreset,
    width: number,
    height: number,
): ResolvedBoardLayout {
    if (preset !== "auto") {
        return preset;
    }
    if (width > 0) {
        const isLandscape = height > 0 && width > height;
        if (width < STACKED_MIN_LANDSCAPE_WIDTH) {
            return "stacked";
        }
        if (!isLandscape && width < STACKED_MAX_WIDTH) {
            return "stacked";
        }
        if (height > 0 && width < STACKED_PORTRAIT_MAX_WIDTH && height > width * 1.15) {
            return "stacked";
        }
        if (width < TABBED_MAX_WIDTH || (height > 0 && height < TABBED_MAX_HEIGHT)) {
            return "tabbed";
        }
    }
    return "split";
}

export function usesTabbedPanels(layout: ResolvedBoardLayout): boolean {
    return layout !== "split";
}

export function getDefaultMosaicNode(layout: ResolvedBoardLayout): MosaicNode<BoardViewId> {
    switch (layout) {
        case "tabbed":
            return DEFAULT_TABBED_NODE;
        case "stacked":
            return DEFAULT_STACKED_NODE;
        case "split":
            return DEFAULT_SPLIT_NODE;
    }
}

function collectLeaves(node: MosaicNode<BoardViewId> | null, out: Set<BoardViewId>): void {
    if (!node) return;
    if (typeof node === "string") {
        out.add(node);
        return;
    }
    collectLeaves(node.first, out);
    collectLeaves(node.second, out);
}

/**
 * Ensures a persisted Mosaic tree contains exactly the tiles expected by the
 * active board layout mode, falling back to that mode's default if not.
 */
export function sanitizeMosaicNode(
    node: MosaicNode<BoardViewId> | null,
    layout: ResolvedBoardLayout,
): MosaicNode<BoardViewId> {
    if (!node) return getDefaultMosaicNode(layout);
    const leaves = new Set<BoardViewId>();
    collectLeaves(node, leaves);
    if (layout === "split") {
        if (
            leaves.size === 3 &&
            leaves.has("left") &&
            leaves.has("topRight") &&
            leaves.has("bottomRight")
        ) {
            return node;
        }
        return DEFAULT_SPLIT_NODE;
    }
    if (leaves.size === 2 && leaves.has("left") && leaves.has("topRight")) {
        return node;
    }
    return getDefaultMosaicNode(layout);
}

/**
 * When leaving tabbed/stacked mode back to 3-pane split, the "moves" tab is no
 * longer rendered inside #topRight; fall back to the configured default tab.
 */
export function resolveAnalysisPanelTab(
    selected: string,
    defaultTab: string,
    tabbed: boolean,
): string {
    if (!tabbed && selected === "moves") {
        return defaultTab || "info";
    }
    return selected;
}

export const BOARD_LAYOUT_LABELS: Record<ResolvedBoardLayout, string> = {
    split: "Split (3-Pane)",
    tabbed: "Board + Tabs",
    stacked: "Stacked",
};
