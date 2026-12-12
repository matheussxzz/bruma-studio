import { useEffect, useRef, useState } from "react";
import type { Track } from "../../ipc/types";

export type TrackMenuAt = { x: number; y: number; track: Track; number: number };

interface Props {
  at: TrackMenuAt;
  totalHours: number;
  onClose: () => void;
  onDelete: (track: Track) => void;
  /** Pedido em texto para o Diretor, já dizendo a camada pelo número. */
  onAsk: (text: string) => void;
}

/** Menu do botão direito numa camada: excluir, estender e editar a narrativa pelo Diretor. */
export function TrackContextMenu({ at, totalHours, onClose, onDelete, onAsk }: Props) {
  const [mode, setMode] = useState<"menu" | "extend" | "story">("menu");
  const [hours, setHours] = useState(() => Math.min(totalHours, 7));
  const [minutes, setMinutes] = useState(30);
  const [story, setStory] = useState("");
  const box = useRef<HTMLDivElement>(null);
  const label = `camada #${at.number} (${at.track.name})`;
  const thunder = /trov|thunder/i.test(at.track.name + " " + (at.track.role ?? ""));

  useEffect(() => {
    const away = (event: PointerEvent) => { if (!box.current?.contains(event.target as Node)) onClose(); };
    const key = (event: KeyboardEvent) => { if (event.key === "Escape") onClose(); };
    window.addEventListener("pointerdown", away, true);
    window.addEventListener("keydown", key);
    return () => { window.removeEventListener("pointerdown", away, true); window.removeEventListener("keydown", key); };
  }, [onClose]);
  useEffect(() => { box.current?.querySelector<HTMLElement>("button, textarea, input")?.focus(); }, [mode]);

  const ask = (text: string) => { onAsk(text); onClose(); };
  const style = { left: Math.min(at.x, window.innerWidth - 300), top: Math.min(at.y, window.innerHeight - 260) };

  return <div ref={box} className="pv-ctx" role="menu" aria-label={`Ações da ${label}`} style={style} onContextMenu={e => e.preventDefault()}>
    <div className="pv-ctx-title"><b>{at.number}</b>{at.track.name} · {at.track.segments.length} {at.track.segments.length===1?"clipe":"clipes"}</div>
    {mode === "menu" && <>
      <button type="button" role="menuitem" onClick={() => setMode("extend")}>Estender…</button>
      <button type="button" role="menuitem" onClick={() => setMode("story")}>Editar narrativa…</button>
      <hr />
      <button type="button" role="menuitem" className="pv-ctx-danger" disabled={at.track.role === "base_ambience"}
        title={at.track.role === "base_ambience" ? "A camada base não pode ser excluída" : undefined}
        onClick={() => { onDelete(at.track); onClose(); }}>Excluir camada</button>
    </>}
    {mode === "extend" && <form className="pv-ctx-form" onSubmit={e => e.preventDefault()}>
      {thunder && <label>Mais trovões até
        <span><input type="number" min={0.5} max={totalHours} step={0.5} value={hours} onChange={e => setHours(Number(e.target.value))} /> h</span>
        <button type="button" onClick={() => ask(`Na ${label}: espalhe mais trovões até ${hours}h do vídeo.`)}>Aplicar</button>
      </label>}
      <label>Estender o áudio em
        <span><input type="number" min={1} max={600} step={1} value={minutes} onChange={e => setMinutes(Number(e.target.value))} /> min</span>
        <button type="button" onClick={() => ask(`Estenda a ${label} por mais ${minutes} minutos, continuando o som de onde ela termina.`)}>Aplicar</button>
      </label>
    </form>}
    {mode === "story" && <form className="pv-ctx-form" onSubmit={e => { e.preventDefault(); if (story.trim()) ask(`Na ${label}: ${story.trim()}`); }}>
      <textarea rows={3} value={story} onChange={e => setStory(e.target.value)}
        placeholder="Ex.: chuva mais leve até 5h, depois parar e voltar mais forte às 7h" />
      <button type="submit" disabled={!story.trim()}>Mandar ao Diretor</button>
    </form>}
  </div>;
}
