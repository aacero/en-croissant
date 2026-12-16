import { describe, expect, it } from "vitest";
import { parseUiScalePref, resolveUiScale, uiScaleFontMultiplier } from "../uiScale";

describe("uiScale", () => {
    it("parses valid preferences and defaults invalid values to auto", () => {
        expect(parseUiScalePref("auto")).toBe("auto");
        expect(parseUiScalePref("compact")).toBe("compact");
        expect(parseUiScalePref("normal")).toBe("normal");
        expect(parseUiScalePref("tablet")).toBe("tablet");
        expect(parseUiScalePref("large")).toBe("large");
        expect(parseUiScalePref("bogus")).toBe("auto");
        expect(parseUiScalePref(null)).toBe("auto");
    });

    it("resolves auto to tablet on coarse touch pointers and normal on fine pointers", () => {
        expect(resolveUiScale("auto", true)).toBe("tablet");
        expect(resolveUiScale("auto", false)).toBe("normal");
    });

    it("respects explicit scale overrides regardless of pointer type", () => {
        expect(resolveUiScale("compact", true)).toBe("compact");
        expect(resolveUiScale("normal", true)).toBe("normal");
        expect(resolveUiScale("tablet", false)).toBe("tablet");
        expect(resolveUiScale("large", false)).toBe("large");
    });

    it("scales root font multipliers monotonically from compact to large", () => {
        expect(uiScaleFontMultiplier("compact")).toBeLessThan(uiScaleFontMultiplier("normal"));
        expect(uiScaleFontMultiplier("normal")).toBe(1);
        expect(uiScaleFontMultiplier("tablet")).toBeGreaterThan(1);
        expect(uiScaleFontMultiplier("large")).toBeGreaterThan(uiScaleFontMultiplier("tablet"));
    });
});
