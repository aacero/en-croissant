import { describe, expect, it, vi, beforeEach } from "vitest";
import { basename, dirname, join, resolve, sep } from "./api-path";
import { convertFileSrc, invoke } from "./api-core";

describe("web-shim api-path", () => {
  it("resolves, joins, and splits POSIX paths", async () => {
    expect(sep()).toBe("/");
    expect(await join("/data", "db", "games.duckdb")).toBe("/data/db/games.duckdb");
    expect(await resolve("/data/db", "../puzzles", "lichess.db3")).toBe(
      "/data/puzzles/lichess.db3",
    );
    expect(await basename("/data/db/games.pgn", ".pgn")).toBe("games");
    expect(await dirname("/data/db/games.pgn")).toBe("/data/db");
  });
});

describe("web-shim api-core", () => {
  beforeEach(() => {
    vi.restoreAllMocks();
  });

  it("serializes BigInt values and returns JSON payload", async () => {
    const mockFetch = vi.spyOn(window, "fetch").mockResolvedValueOnce(
      new Response(JSON.stringify({ ok: true }), {
        status: 200,
        headers: { "Content-Type": "application/json" },
      }),
    );

    const res = await invoke("start_game", {
      gameId: "g1",
      config: { timeControl: { initialTime: BigInt(300000), increment: BigInt(2000) } },
    });

    expect(res).toEqual({ ok: true });
    expect(mockFetch).toHaveBeenCalledTimes(1);
    const [url, init] = mockFetch.mock.calls[0];
    expect(url).toBe("/api/invoke/start_game");
    expect(JSON.parse(init?.body as string)).toEqual({
      gameId: "g1",
      config: { timeControl: { initialTime: 300000, increment: 2000 } },
    });
  });

  it("rejects with a plain string on command error (tauri-specta contract)", async () => {
    vi.spyOn(window, "fetch").mockResolvedValueOnce(
      new Response(JSON.stringify({ error: "Game not found" }), {
        status: 400,
        headers: { "Content-Type": "application/json" },
      }),
    );

    try {
      await invoke("get_game_state", { gameId: "missing" });
      expect.unreachable("should reject");
    } catch (e) {
      expect(typeof e).toBe("string");
      expect(e).toBe("Game not found");
    }
  });

  it("converts local paths to /api/asset and leaves HTTP URLs untouched", () => {
    expect(convertFileSrc("https://example.com/img.png")).toBe(
      "https://example.com/img.png",
    );
    expect(convertFileSrc("/data/sound/Move.mp3")).toContain(
      "/api/asset?path=%2Fdata%2Fsound%2FMove.mp3",
    );
  });
});
