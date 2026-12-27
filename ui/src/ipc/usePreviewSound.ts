import { useCallback, useEffect, useRef, useState } from "react";
import { api } from "./api";

/** Ouvir uma gravação do acervo numa lista: um som por vez, que para ao fechar a lista. */
export function usePreviewSound(report: (message: string) => void) {
  const [playing, setPlaying] = useState("");
  const audio = useRef<HTMLAudioElement>(null);
  const run = useRef(0);
  const stop = useCallback(() => {
    run.current++;
    audio.current?.pause();
    audio.current = null;
    setPlaying("");
  }, []);
  useEffect(() => stop, [stop]);
  const toggle = async (clipId: string) => {
    const same = playing === clipId;
    stop();
    if (same) return;
    const mine = run.current;
    setPlaying(clipId);
    try {
      const sound = new Audio("data:audio/wav;base64," + await api.libraryPreview(clipId));
      if (mine !== run.current) return;
      audio.current = sound;
      sound.onended = stop;
      await sound.play();
    } catch (cause) {
      if (mine === run.current) { stop(); report(String(cause)); }
    }
  };
  return { playing, toggle, stop };
}
