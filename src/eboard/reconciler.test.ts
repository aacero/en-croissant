import { describe, expect, it } from "vitest";
import {
  isOnlySideKingLifted,
  isPotentialCastleRookMove,
  moveHintSquares,
  reconcileBoardPlacement,
} from "./reconciler";

const START_FEN = "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1";
const AFTER_E4_FEN = "rnbqkbnr/pppppppp/8/8/4P3/8/PPPP1PPP/RNBQKBNR b KQkq - 0 1";
const CASTLE_READY_FEN = "r3k2r/pppppppp/8/8/8/8/PPPPPPPP/R3K2R w KQkq - 0 1";

describe("eboard reconciler", () => {
  it("detects synced positions, moves, takebacks, and mismatches", () => {
    expect(
      reconcileBoardPlacement("rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR", START_FEN),
    ).toEqual({ kind: "synced" });

    expect(
      reconcileBoardPlacement("rnbqkbnr/pppppppp/8/8/4P3/8/PPPP1PPP/RNBQKBNR", START_FEN),
    ).toEqual({ kind: "move", uci: "e2e4" });

    expect(
      reconcileBoardPlacement(
        "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR",
        AFTER_E4_FEN,
        START_FEN,
      ),
    ).toEqual({ kind: "takeback" });

    const mismatch = reconcileBoardPlacement(
      "rnbqkbnr/pppppppp/8/8/8/8/PPPP1PPP/RNBQKBNR",
      START_FEN,
    );
    expect(mismatch).toEqual({ kind: "mismatch", diffSquares: ["e2"] });
  });

  it("normalizes standard castling UCI and detects rook-first castling deferral", () => {
    expect(
      reconcileBoardPlacement(
        "r3k2r/pppppppp/8/8/8/8/PPPPPPPP/R4RK1",
        CASTLE_READY_FEN,
      ),
    ).toEqual({ kind: "move", uci: "e1g1" });

    expect(isPotentialCastleRookMove(CASTLE_READY_FEN, "h1f1")).toBe(true);
    expect(isPotentialCastleRookMove(CASTLE_READY_FEN, "a1d1")).toBe(true);
    expect(isPotentialCastleRookMove(CASTLE_READY_FEN, "a1b1")).toBe(false);

    expect(moveHintSquares("e1h1", CASTLE_READY_FEN)).toEqual(["e1", "g1"]);
    expect(moveHintSquares("e1a1", CASTLE_READY_FEN)).toEqual(["e1", "c1"]);
  });

  it("detects when only the player's own king is lifted for Quiz hint", () => {
    const whiteKingLifted = "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQ1BNR";
    expect(isOnlySideKingLifted(whiteKingLifted, START_FEN, "white")).toBe(true);
    expect(isOnlySideKingLifted(whiteKingLifted, START_FEN, "black")).toBe(false);

    // Lifting king plus another piece must NOT trigger hint
    const twoLifted = "rnbqkbnr/pppppppp/8/8/8/8/PPPP1PPP/RNBQ1BNR";
    expect(isOnlySideKingLifted(twoLifted, START_FEN, "white")).toBe(false);
  });
});
