import { useEffect, useRef, useState } from "react";
import type { ClipEdit, FadeCurve, Segment, Track } from "../../ipc/types";
import { useStudio } from "../../stores/studioStore";
import { continuousJoins } from "./clipEdits";
import { clipGain } from "./envelope";
import type { RandomRepeat } from "./timeRange";

export type TrackMenuAt = { x: number; y: number; track: Track; number: number;
  /** Clipe e instante sob o ponteiro, quando o clique foi na timeline. */
  clip?: Segment; time?: number; start?: "repeat";
  /** Emenda sob o ponteiro. */
  join?: { incomingId: string; start: number; end: number } };

const CURVES: [FadeCurve, string][] = [["equal_power", "Equal-Power"], ["linear", "Linear"], ["s_curve", "S-Curve"], ["logarithmic", "Logarítmica"]];

interface Props {
  at: TrackMenuAt;
  totalHours: number;
  onExtend: (target: number) => Promise<void>;
  onClose: () => void;
  canPaste: boolean;
  onClip: {
    copy: (ids: string[]) => void; paste: (at?: number) => void; remove: (ids: string[]) => void;
    repeat: (trackId: string, clipId: string, copies: number, gapSec: number) => void; gain: (clipId: string, db: number) => void;
    scatter: (trackId: string, clipId: string, options: RandomRepeat) => void; join: (clipId: string, change: ClipEdit) => void;
  };
  onDuplicateLayer: (track: Track) => void;
  onDelete: (track: Track) => void;
  /** Pedido em texto para o Diretor, já dizendo a camada pelo número. */
  onAsk: (text: string) => void;
}

/** Menu do botão direito: ações do clipe (copiar, repetir, volume) e da camada (duplicar, estender, excluir). */
export function TrackContextMenu({ at, totalHours, onExtend, onClose, canPaste, onClip, onDuplicateLayer, onDelete, onAsk }: Props) {
  const [mode, setMode] = useState<"menu" | "extend" | "story" | "repeat">(at.start ?? "menu");
  const clip = at.clip;
  const [copies, setCopies] = useState("3");
  const [gap, setGap] = useState(clip?.remix_mode === "OneShot_Event" ? "5" : "0");
  const [unit, setUnit] = useState(60);
  const [longest, setLongest] = useState("7");
  const [vary, setVary] = useState({ gain: "2", pan: "30" });
  const [db, setDb] = useState(() => String(clip ? Math.round(clipGain(clip) * 10) / 10 : 0));
  const joined = at.join && at.track.segments.find(s => s.segment_id === at.join!.incomingId);
  const [curve, setCurve] = useState<FadeCurve>(joined?.edit?.join_curve ?? "equal_power");
  const [joinSec, setJoinSec] = useState(() => at.join ? (at.join.end - at.join.start).toFixed(2) : "");
  const number = (text: string) => Number(text.replace(",", ".").replace("−", "-"));
  // O menu fica aberto entre ajustes: compara com a timeline de agora, não com a de quando ele abriu.
  const live = () => useStudio.getState().project?.edl?.tracks.find(t => t.id === at.track.id)?.segments ?? [];
  const applyGain = (text: string) => {
    const now = live().find(s => s.segment_id === clip?.segment_id), n = Math.max(-60, Math.min(12, number(text)));
    if (now && Number.isFinite(n) && Math.abs(n - clipGain(now)) > .005) onClip.gain(now.segment_id, n);
  };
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

  const [random, setRandom] = useState(thunder);
  // Trovão nasce sorteado de 2 a 7 min: intervalo igual soa como repetição.
  useEffect(() => { if (thunder) setGap("2"); }, [thunder]);

  useEffect(() => {
    const away = (event: PointerEvent) => { if (!box.current?.contains(event.target as Node)) onClose(); };
    const key = (event: KeyboardEvent) => { if (event.key === "Escape") onClose(); };
    window.addEventListener("pointerdown", away, true);
    window.addEventListener("keydown", key);
    return () => { window.removeEventListener("pointerdown", away, true); window.removeEventListener("keydown", key); };
  }, [onClose]);
  useEffect(() => { box.current?.querySelector<HTMLElement>("button, textarea, input")?.focus(); }, [mode]);

  const ask = (text: string) => { onAsk(text); onClose(); };
  const act = (action: () => void) => () => { action(); onClose(); };
  const repeat = (count: number) => {
    try {
      const seconds = Math.max(0, number(gap) || 0) * unit;
      if (random) onClip.scatter(at.track.id, clip!.segment_id, { minSec: seconds, maxSec: number(longest) * unit, copies: count, gainDb: Math.abs(number(vary.gain)) || 0, pan: Math.min(1, Math.abs(number(vary.pan)) / 100 || 0) });
      else onClip.repeat(at.track.id, clip!.segment_id, count, seconds);
      onClose();
    }
    catch (cause) { setError(cause instanceof Error ? cause.message : String(cause)); }
  };
  const style = { left: Math.min(at.x, window.innerWidth - 300), top: Math.min(at.y, window.innerHeight - (clip ? 560 : 360)) };

  return <div ref={box} className="pv-ctx" role="menu" aria-label={`Ações da ${label}`} style={style} onContextMenu={e => e.preventDefault()}>
    <div className="pv-ctx-title"><b>{at.number}</b>{at.track.name} · {at.track.segments.length} {at.track.segments.length===1?"clipe":"clipes"}</div>
    {mode === "menu" && <>
      {clip && <>
        <button type="button" role="menuitem" onClick={act(() => onClip.copy([clip.segment_id]))}>Copiar clipe</button>
        <button type="button" role="menuitem" onClick={() => setMode("repeat")}>Repetir na camada…</button>
        <div className="pv-ctx-form"><label>Ganho do clipe<span><input aria-label="Ganho do clipe em dB" style={{ width: 62 }} inputMode="decimal" value={db}
          onChange={e => setDb(e.target.value)} onBlur={e => applyGain(e.target.value)} onKeyDown={e => { if (e.key === "Enter") applyGain(e.currentTarget.value); }} /> dB</span></label>
          <input type="range" aria-label="Ganho do clipe" min={-30} max={12} step={0.5} value={Number.isFinite(number(db)) ? number(db) : 0}
            onChange={e => setDb(e.target.value)} onPointerUp={e => applyGain(e.currentTarget.value)} onKeyUp={e => applyGain(e.currentTarget.value)} /></div>
        <button type="button" role="menuitem" className="pv-ctx-danger" onClick={act(() => onClip.remove([clip.segment_id]))}>Excluir clipe</button>
      </>}
      {at.join && joined && <div className="pv-ctx-form">
        <label>Curva da emenda<select value={curve} onChange={e => { const next = e.target.value as FadeCurve; setCurve(next); onClip.join(joined.segment_id, { join_curve: next }); }}>
          {CURVES.map(([id, name]) => <option key={id} value={id}>{name}</option>)}</select></label>
        <label>Duração da emenda<span><input aria-label="Duração da emenda em segundos" style={{ width: 62 }} inputMode="decimal" value={joinSec} onChange={e => setJoinSec(e.target.value)}
          onBlur={() => { const n = number(joinSec), now = continuousJoins(live()).find(j => j.incomingId === joined.segment_id); if (n > 0 && now && Math.abs(n - (now.end - now.start)) > .005) onClip.join(joined.segment_id, { join_sec: Math.max(.05, Math.min(1800, n)) }); }}
          onKeyDown={e => { if (e.key === "Enter") e.currentTarget.blur(); }} /> s</span></label>
      </div>}
      {canPaste && <button type="button" role="menuitem" onClick={act(() => onClip.paste(at.time))}>{at.time === undefined ? "Colar no cursor" : "Colar aqui"}</button>}
      {(clip || canPaste) && <hr />}
      <button type="button" role="menuitem" onClick={act(() => onDuplicateLayer(at.track))}>Duplicar camada</button>
      <button type="button" role="menuitem" onClick={() => setMode("extend")}>Estender…</button>
      <button type="button" role="menuitem" onClick={() => setMode("story")}>Editar narrativa…</button>
      <hr />
      <button type="button" role="menuitem" className="pv-ctx-danger" disabled={at.track.role === "base_ambience"}
        title={at.track.role === "base_ambience" ? "A camada base não pode ser excluída" : undefined}
        onClick={() => { onDelete(at.track); onClose(); }}>Excluir camada</button>
    </>}
    {mode === "repeat" && clip && <form className="pv-ctx-form" noValidate onSubmit={e => { e.preventDefault(); repeat(Math.max(1, Math.floor(Number(copies)) || 1)); }}>
      <label>Cópias<input type="number" min={1} max={400} value={copies} onChange={e => setCopies(e.target.value)} /></label>
      <label>Intervalo sorteado<input type="checkbox" checked={random} onChange={e => setRandom(e.target.checked)} /></label>
      <label>{random ? "Mínimo" : "Intervalo entre elas"}<span><input type="number" min={0} step={0.5} value={gap} onChange={e => setGap(e.target.value)} />
        <select aria-label="Unidade" value={unit} onChange={e => setUnit(+e.target.value)}><option value={60}>min</option><option value={1}>s</option></select></span></label>
      {random && <>
        <label>Máximo<span><input type="number" min={0} step={0.5} value={longest} onChange={e => setLongest(e.target.value)} /> {unit === 60 ? "min" : "s"}</span></label>
        <label>Variar volume<span>± <input type="number" min={0} max={12} step={0.5} value={vary.gain} onChange={e => setVary({ ...vary, gain: e.target.value })} /> dB</span></label>
        <label>Variar lado<span>± <input type="number" min={0} max={100} step={5} value={vary.pan} onChange={e => setVary({ ...vary, pan: e.target.value })} /> %</span></label>
      </>}
      <span>{random ? "Cada cópia cai num tempo, volume e lado diferentes." : Number(gap) > 0 ? "Silêncio entre uma cópia e outra." : "Sem intervalo, as cópias se emendam."}</span>
      {error && <div role="alert">{error}</div>}
      <button type="submit">Repetir</button>
      <button type="button" onClick={() => repeat(Infinity)}>Até o fim da sessão</button>
    </form>}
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
