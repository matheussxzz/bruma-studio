import { useEffect, useRef, useState } from "react";
import type { Track } from "../../ipc/types";

export type TrackMenuAt = { x: number; y: number; track: Track; number: number };

interface Props {
  at: TrackMenuAt;
  totalHours: number;
  onExtend: (target: number) => Promise<void>;
  onClose: () => void;
  onDelete: (track: Track) => void;
  /** Pedido em texto para o Diretor, já dizendo a camada pelo número. */
  onAsk: (text: string) => void;
}

/** Menu do botão direito numa camada: excluir, estender e editar a narrativa pelo Diretor. */
export function TrackContextMenu({ at, totalHours, onExtend, onClose, onDelete, onAsk }: Props) {
  const [mode, setMode] = useState<"menu" | "extend" | "story">("menu");
  const [hours, setHours] = useState(() => Math.min(totalHours, 7));
  const last = at.track.segments.reduce((t,s) => Math.max(t,s.timeline_end_sec),0);
  const limit = Math.round(totalHours*3600);
  const clock = (t:number) => [Math.floor(t/3600),Math.floor(t/60)%60,Math.floor(t)%60].map(n=>String(n).padStart(2,"0")).join(":");
  const [amount,setAmount] = useState(String(Math.min(30,Math.floor((limit-last)/60))));
  const [absolute,setAbsolute] = useState(limit-last<60);
  const [until,setUntil] = useState(clock(Math.min(limit,Math.floor(last)+1800)));
  const [error,setError] = useState("");
  const [pending,setPending] = useState(false);
  const target = absolute ? (/^\d{1,2}:[0-5]\d(:[0-5]\d)?$/.test(until) ?
    until.split(":").reduce((t,n,i)=>t+Number(n)*[3600,60,1][i],0) : NaN) : last + Number(amount)*60;
  const valid = target > last && target <= limit && at.track.segments.length>0;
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
  const style = { left: Math.min(at.x, window.innerWidth - 300), top: Math.min(at.y, window.innerHeight - 360) };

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
    {mode === "extend" && <form className="pv-ctx-form" noValidate onSubmit={async e => {
      e.preventDefault();
      if (!valid || pending) return;
      setPending(true);
      try { await onExtend(target); onClose(); }
      catch (e) { setError(String(e)); setPending(false); }
    }}>
      {thunder && <label>Mais trovões até
        <span><input type="number" min={0.5} max={totalHours} step={0.5} value={hours} onChange={e => setHours(Number(e.target.value))} /> h</span>
        <button type="button" onClick={() => ask(`Na ${label}: espalhe mais trovões até ${hours}h do vídeo.`)}>Aplicar</button>
      </label>}
      <div>Fim atual · {clock(last)}</div>
      {last >= limit ? <span>A camada já chega ao fim do projeto.</span> : <>
        <div className="ext-mode">
          <button type="button" aria-pressed={!absolute} onClick={()=>setAbsolute(false)}>Somar minutos</button>
          <button type="button" aria-pressed={absolute} onClick={()=>setAbsolute(true)}>Até o tempo</button>
        </div>
        {absolute ? <label>Fim (h:min:s)<input style={{width:92}} value={until} onChange={e=>setUntil(e.target.value)} /></label>
          : <label>Adicionar<span><input type="number" min="1" value={amount} onChange={e=>setAmount(e.target.value)}/> min</span></label>}
        <span aria-live="polite">{valid ? "Novo fim · "+clock(target) : "Escolha um fim após "+clock(last)+" até "+clock(limit)}</span>
        {error && <div role="alert">{error}</div>}
        <button type="submit" disabled={!valid || pending}>{pending?"Salvando…":"Estender camada"}</button>
      </>}
    </form>}
    {mode === "story" && <form className="pv-ctx-form" onSubmit={e => { e.preventDefault(); if (story.trim()) ask(`Na ${label}: ${story.trim()}`); }}>
      <textarea rows={3} value={story} onChange={e => setStory(e.target.value)}
        placeholder="Ex.: chuva mais leve até 5h, depois parar e voltar mais forte às 7h" />
      <button type="submit" disabled={!story.trim()}>Mandar ao Diretor</button>
    </form>}
  </div>;
}
