import {
  createContext,
  useCallback,
  useContext,
  useEffect,
  useMemo,
  useRef,
  useState,
  type ReactNode,
} from "react";
import { useEboard, type UseEboardResult } from "./useEboard";

export interface EboardTarget {
  /** Unique identifier for the current active board view & position */
  positionKey: string;
  currentFen: string;
  parentFen: string | null;
  /** Current on-screen board orientation (used when physical orientation is "auto") */
  orientation: "white" | "black";
  nextMainlineUci?: string;
  quizColor: "white" | "black" | null;
  quizMode: boolean;
  allowMoves: boolean;
  allowTakeback: boolean;
  onBoardMove: (uci: string) => void;
  onBoardTakeback: () => void;
}

export interface EboardContextValue extends UseEboardResult {
  activeTarget: EboardTarget | null;
  registerTarget: (id: symbol, target: EboardTarget) => void;
  unregisterTarget: (id: symbol) => void;
}

const EboardContext = createContext<EboardContextValue | null>(null);

export function EboardProvider({ children }: { children: ReactNode }) {
  const [targetEntry, setTargetEntry] = useState<{
    id: symbol;
    target: EboardTarget;
  } | null>(null);

  const registerTarget = useCallback((id: symbol, target: EboardTarget) => {
    setTargetEntry({ id, target });
  }, []);

  const unregisterTarget = useCallback((id: symbol) => {
    setTargetEntry((prev) => (prev && prev.id === id ? null : prev));
  }, []);

  const activeTarget = targetEntry?.target ?? null;
  const activeTargetRef = useRef(activeTarget);
  activeTargetRef.current = activeTarget;

  const handleBoardMove = useCallback((uci: string) => {
    const t = activeTargetRef.current;
    if (t && t.allowMoves) {
      t.onBoardMove(uci);
    }
  }, []);

  const handleBoardTakeback = useCallback(() => {
    const t = activeTargetRef.current;
    if (t && t.allowTakeback) {
      t.onBoardTakeback();
    }
  }, []);

  const eboard = useEboard({
    positionKey: activeTarget?.positionKey ?? "none",
    currentFen: activeTarget?.currentFen ?? "",
    parentFen: activeTarget?.parentFen ?? null,
    screenOrientation: activeTarget?.orientation ?? "white",
    nextMainlineUci: activeTarget?.nextMainlineUci,
    quizColor: activeTarget?.quizColor ?? null,
    quizMode: activeTarget?.quizMode ?? false,
    allowMoves: activeTarget?.allowMoves ?? false,
    allowTakeback: activeTarget?.allowTakeback ?? false,
    onBoardMove: handleBoardMove,
    onBoardTakeback: handleBoardTakeback,
  });

  const value = useMemo<EboardContextValue>(
    () => ({
      ...eboard,
      activeTarget,
      registerTarget,
      unregisterTarget,
    }),
    [eboard, activeTarget, registerTarget, unregisterTarget],
  );

  return (
    <EboardContext.Provider value={value}>{children}</EboardContext.Provider>
  );
}

export function useEboardContext(): EboardContextValue | null {
  return useContext(EboardContext);
}

/**
 * Registers the calling board view as the active e-board consumer while mounted.
 */
export function useEboardTarget(target: EboardTarget | null): EboardContextValue | null {
  const ctx = useContext(EboardContext);
  const idRef = useRef<symbol | null>(null);
  if (!idRef.current) {
    idRef.current = Symbol("eboard-target");
  }

  const registerTarget = ctx?.registerTarget;
  const unregisterTarget = ctx?.unregisterTarget;

  useEffect(() => {
    const id = idRef.current!;
    if (!registerTarget || !unregisterTarget) return;
    if (target) {
      registerTarget(id, target);
    } else {
      unregisterTarget(id);
    }
  }, [
    registerTarget,
    unregisterTarget,
    target?.positionKey,
    target?.currentFen,
    target?.parentFen,
    target?.orientation,
    target?.nextMainlineUci,
    target?.quizColor,
    target?.quizMode,
    target?.allowMoves,
    target?.allowTakeback,
    target?.onBoardMove,
    target?.onBoardTakeback,
    target !== null,
  ]);

  useEffect(() => {
    const id = idRef.current!;
    return () => {
      unregisterTarget?.(id);
    };
  }, [unregisterTarget]);

  return ctx;
}
