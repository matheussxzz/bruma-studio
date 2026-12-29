import type { Edl } from "../../ipc/types";
import { useStudio } from "../../stores/studioStore";
import { toast } from "../../Toasts";
import { plural } from "../../text";
import { duplicateClip } from "./clipEdits";
import { copyOf, useTools } from "./tools";

/** Duplica pelo ajuste atual e avisa o que mudou. Sem espaço livre, oferece empurrar os seguintes. */
export function duplicateWithNotice(trackId: string, clipId: string, save: (next: Edl, ids: string[]) => void, ripple = useTools.getState().ripple) {
  const edl = useStudio.getState().project?.edl;
  if (!edl) return;
  try {
    const { edl: next, id, cut } = duplicateClip(edl, trackId, clipId, ripple);
    copyOf.set(id, clipId);
    save(next, [id]);
    if (cut) toast(`${plural(cut, "clipe passou", "clipes passaram")} do fim da sessão e ${cut === 1 ? "foi cortado" : "foram cortados"}. Ctrl+Z desfaz.`, { ms: 8000 });
    else toast(ripple ? "Clipe duplicado. Os seguintes andaram para abrir espaço." : "Clipe duplicado no próximo espaço livre.");
  } catch (cause) {
    toast(cause instanceof Error ? cause.message : String(cause), { error: true,
      ...(ripple ? {} : { action: { label: "Empurrar os seguintes", run: () => duplicateWithNotice(trackId, clipId, save, true) } }) });
  }
}
