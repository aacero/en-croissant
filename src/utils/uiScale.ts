export type UiScalePref = "auto" | "compact" | "normal" | "tablet" | "large";
export type ResolvedUiScale = "compact" | "normal" | "tablet" | "large";

export const UI_SCALE_OPTIONS: readonly {
    value: UiScalePref;
    label: string;
}[] = [
    { value: "auto", label: "Auto" },
    { value: "compact", label: "Compact" },
    { value: "normal", label: "Normal" },
    { value: "tablet", label: "Tablet" },
    { value: "large", label: "Large" },
];

export const UI_SCALE_LABELS: Record<ResolvedUiScale, string> = {
    compact: "Compact",
    normal: "Normal",
    tablet: "Tablet",
    large: "Large",
};

export function isCoarsePointer(): boolean {
    if (typeof window === "undefined" || !window.matchMedia) return false;
    return window.matchMedia("(pointer: coarse)").matches;
}

export function parseUiScalePref(value: unknown): UiScalePref {
    if (
        value === "auto" ||
        value === "compact" ||
        value === "normal" ||
        value === "tablet" ||
        value === "large"
    ) {
        return value;
    }
    return "auto";
}

export function resolveUiScale(pref: UiScalePref, coarsePointer: boolean): ResolvedUiScale {
    if (pref === "auto") {
        return coarsePointer ? "tablet" : "normal";
    }
    return pref;
}

/**
 * Root font-size multiplier applied on top of the user's configured fontSizeAtom
 * (which defaults to 100%). Because Mantine sizes components in rem, this scales
 * typography and spacing smoothly across mouse and touch devices.
 */
export function uiScaleFontMultiplier(scale: ResolvedUiScale): number {
    switch (scale) {
        case "compact":
            return 0.94;
        case "normal":
            return 1;
        case "tablet":
            return 1.12;
        case "large":
            return 1.22;
    }
}
