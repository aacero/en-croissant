import { describe, expect, it } from "vitest";
import {
    DEFAULT_SPLIT_NODE,
    DEFAULT_STACKED_NODE,
    DEFAULT_TABBED_NODE,
    parseBoardLayoutPreset,
    resolveAnalysisPanelTab,
    resolveBoardLayout,
    sanitizeMosaicNode,
    usesTabbedPanels,
} from "../boardLayout";

describe("boardLayout", () => {
    describe("resolveBoardLayout", () => {
        it("respects explicit presets regardless of container size", () => {
            expect(resolveBoardLayout("split", 600, 500)).toBe("split");
            expect(resolveBoardLayout("tabbed", 1900, 1000)).toBe("tabbed");
            expect(resolveBoardLayout("stacked", 1900, 1000)).toBe("stacked");
        });

        it("picks stacked for portrait phones, Evo, and tall portrait tablets", () => {
            expect(resolveBoardLayout("auto", 360, 740)).toBe("stacked");
            expect(resolveBoardLayout("auto", 756, 1100)).toBe("stacked");
            expect(resolveBoardLayout("auto", 849, 900)).toBe("stacked");
            // Tall portrait tablet (e.g. iPad Pro 12.9" portrait minus chrome)
            expect(resolveBoardLayout("auto", 960, 1280)).toBe("stacked");
            // Ultra-narrow even if short
            expect(resolveBoardLayout("auto", 520, 400)).toBe("stacked");
        });

        it("picks tabbed (Board + Tabs) for landscape phones, tablets, and small laptops", () => {
            // Landscape phone (~914x411 minus chrome)
            expect(resolveBoardLayout("auto", 830, 270)).toBe("tabbed");
            // Landscape iPad Mini (~1024x768 minus chrome)
            expect(resolveBoardLayout("auto", 960, 688)).toBe("tabbed");
            // Landscape iPad 11" (~1180x820 minus chrome)
            expect(resolveBoardLayout("auto", 1116, 740)).toBe("tabbed");
            // 13" laptop (~1280x800 minus chrome)
            expect(resolveBoardLayout("auto", 1216, 680)).toBe("tabbed");
            // Wide but short laptop viewport (~1366x768 or 1440x820 minus chrome)
            expect(resolveBoardLayout("auto", 1360, 700)).toBe("tabbed");
        });

        it("picks split (3-pane) for spacious desktop monitors", () => {
            expect(resolveBoardLayout("auto", 1440, 820)).toBe("split");
            expect(resolveBoardLayout("auto", 1856, 960)).toBe("split");
            // Unmeasured initial render defaults safely to split
            expect(resolveBoardLayout("auto", 0, 0)).toBe("split");
        });
    });

    describe("usesTabbedPanels", () => {
        it("returns true for tabbed and stacked, false for split", () => {
            expect(usesTabbedPanels("tabbed")).toBe(true);
            expect(usesTabbedPanels("stacked")).toBe(true);
            expect(usesTabbedPanels("split")).toBe(false);
        });
    });

    describe("sanitizeMosaicNode", () => {
        it("keeps valid persisted trees matching the layout mode", () => {
            const customTabbed = {
                direction: "row" as const,
                first: "left" as const,
                second: "topRight" as const,
                splitPercentage: 60,
            };
            expect(sanitizeMosaicNode(customTabbed, "tabbed")).toEqual(customTabbed);
            expect(sanitizeMosaicNode(DEFAULT_SPLIT_NODE, "split")).toEqual(DEFAULT_SPLIT_NODE);
        });

        it("falls back to defaults if a persisted tree has wrong tiles or is null", () => {
            expect(sanitizeMosaicNode(null, "tabbed")).toEqual(DEFAULT_TABBED_NODE);
            expect(sanitizeMosaicNode(DEFAULT_SPLIT_NODE, "tabbed")).toEqual(DEFAULT_TABBED_NODE);
            expect(sanitizeMosaicNode(DEFAULT_TABBED_NODE, "split")).toEqual(DEFAULT_SPLIT_NODE);
            expect(sanitizeMosaicNode("left", "stacked")).toEqual(DEFAULT_STACKED_NODE);
        });
    });

    describe("resolveAnalysisPanelTab", () => {
        it("keeps moves tab when tabbed panels are active", () => {
            expect(resolveAnalysisPanelTab("moves", "analysis", true)).toBe("moves");
        });

        it("falls back off moves tab when switching back to 3-pane split", () => {
            expect(resolveAnalysisPanelTab("moves", "analysis", false)).toBe("analysis");
            expect(resolveAnalysisPanelTab("moves", "", false)).toBe("info");
        });

        it("preserves non-moves tabs across modes", () => {
            expect(resolveAnalysisPanelTab("database", "info", false)).toBe("database");
            expect(resolveAnalysisPanelTab("database", "info", true)).toBe("database");
        });
    });

    describe("parseBoardLayoutPreset", () => {
        it("accepts valid presets and defaults invalid values to auto", () => {
            expect(parseBoardLayoutPreset("auto")).toBe("auto");
            expect(parseBoardLayoutPreset("tabbed")).toBe("tabbed");
            expect(parseBoardLayoutPreset("split")).toBe("split");
            expect(parseBoardLayoutPreset("stacked")).toBe("stacked");
            expect(parseBoardLayoutPreset("invalid")).toBe("auto");
            expect(parseBoardLayoutPreset(null)).toBe("auto");
        });
    });
});
