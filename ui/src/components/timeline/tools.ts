import { create } from "zustand";
import type { EnvelopeKind } from "./envelope";
import type { TimeRange } from "./timeRange";

export type EnvelopeMode = { scope: "clip" | "track"; kind: EnvelopeKind };
interface Tools {
  tool: "move" | "time"; envelope: EnvelopeMode | null;
  range: TimeRange | null; loop: boolean;
  snap: boolean; tolerance: number; ripple: boolean;
  marks: boolean; help: boolean;
}
const saved = <T,>(key: string, fallback: T): T => { try { return JSON.parse(localStorage.getItem(key) ?? "") as T; } catch { return fallback; } };

/** Ferramentas da timeline. Encaixe e ripple ficam salvos; seleção e loop valem só para a sessão aberta. */
export const useTools = create<Tools>(() => ({
  tool: "move", envelope: null, range: null, loop: false,
  snap: saved("bruma.snap", true), tolerance: saved("bruma.snap.px", 8), ripple: saved<number>("bruma.duplicate.ripple", 0) === 1,
  marks: false, help: false,
}));
useTools.subscribe((now, old) => {
  if (now.snap !== old.snap) localStorage.setItem("bruma.snap", String(now.snap));
  if (now.tolerance !== old.tolerance) localStorage.setItem("bruma.snap.px", String(now.tolerance));
  if (now.ripple !== old.ripple) localStorage.setItem("bruma.duplicate.ripple", now.ripple ? "1" : "0");
});
export const setTools = useTools.setState;

/** Cópia → original. Desfazer a cópia devolve a seleção ao clipe de onde ela saiu. */
export const copyOf = new Map<string, string>();
