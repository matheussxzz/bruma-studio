import { useEffect, useState } from "react";
import type { Edl } from "../../ipc/types";
import { showKey, keysOf, type Action } from "../../shortcuts";
import { fmtClock, parseClock } from "./clock";
import { fixedMark, marksOf, type Mark, type TimeRange } from "./timeRange";
import { setTools, useTools } from "./tools";

const hint = (text: string, action: Action) => `${text} (${showKey(keysOf(action)[0])})`;

/** Campo de tempo: Enter ou sair aplica, Esc desfaz a digitação. Nunca toca nada. */
export function ClockField({ label, value, onChange, disabled }: { label: string; value: number; onChange: (sec: number) => void; disabled?: boolean }) {
  const [draft, setDraft] = useState<string>();
  const apply = () => {
    const sec = draft === undefined ? undefined : parseClock(draft);
    setDraft(undefined);
    if (sec !== undefined && Math.abs(sec - value) > .0005) onChange(sec);
  };
  return <input className="clock-field tabular" aria-label={label} title={label + " · h:mm:ss"} disabled={disabled} value={draft ?? fmtClock(value)}
    onFocus={e => e.target.select()} onChange={e => setDraft(e.target.value)} onBlur={apply}
    onKeyDown={e => { if (e.key === "Enter") e.currentTarget.blur(); if (e.key === "Escape") { e.stopPropagation(); setDraft(undefined); } }} />;
}

const ENVELOPES = [["", "Sem envelope"], ["clip:volume", "Volume do clipe"], ["clip:pan", "Pan do clipe"], ["track:volume", "Volume da faixa"], ["track:pan", "Pan da faixa"]];

export function ToolStrip({ canLoop }: { canLoop: boolean }) {
  const { tool, envelope, loop, snap, tolerance, ripple, marks } = useTools();
  return <div className="tl-tools" role="toolbar" aria-label="Ferramentas da timeline">
    <span role="group" aria-label="Ferramenta">
      <button aria-pressed={tool === "move"} title={hint("Mover: arraste o clipe por qualquer parte; no vazio, seleciona", "tool")} onClick={() => setTools({ tool: "move" })}>Mover</button>
      <button aria-pressed={tool === "time"} title={hint("Tempo: arraste sobre as faixas para marcar um intervalo", "tool")} onClick={() => setTools({ tool: "time" })}>Tempo</button>
    </span>
    <button aria-pressed={ripple} title="Ripple: apagar, aparar e duplicar puxam ou empurram o que vem depois" onClick={() => setTools({ ripple: !ripple })}>Ripple</button>
    <span role="group" aria-label="Encaixe">
      <button aria-pressed={snap} title={hint("Encaixar em clipes, agulha, marcadores e grade", "snap")} onClick={() => setTools({ snap: !snap })}>Encaixe</button>
      <select aria-label="Tolerância do encaixe" disabled={!snap} value={tolerance} onChange={e => setTools({ tolerance: +e.target.value })}>
        {[4, 8, 16, 32].map(px => <option key={px} value={px}>{px} px</option>)}
      </select>
    </span>
    <button aria-pressed={loop} disabled={!loop && !canLoop} title={hint("Repetir o intervalo ou o clipe selecionado", "loop")} onClick={() => setTools({ loop: !loop })}>Loop</button>
    <select aria-label="Envelope editável" title="Clique na linha cria um ponto; arraste move; Alt + clique apaga; Shift + arrastar move o trecho; botão direito alterna reta e suave"
      value={envelope ? `${envelope.scope}:${envelope.kind}` : ""} onChange={e => {
        const [scope, kind] = e.target.value.split(":");
        setTools({ envelope: scope ? { scope, kind } as typeof envelope : null });
      }}>{ENVELOPES.map(([id, name]) => <option key={id} value={id}>{name}</option>)}</select>
    <button aria-pressed={marks} title="Lista de atos e marcadores" onClick={() => setTools({ marks: !marks })}>Marcadores</button>
    <button title={hint("Ver e trocar os atalhos", "help")} aria-label="Atalhos" onClick={() => setTools({ help: true })}>?</button>
  </div>;
}

interface RangeProps {
  edl: Edl; range: TimeRange; trackId: string | null;
  onDelete: (ripple: boolean) => void; onSilence: (seconds: number) => void; onGain: (db: number) => void; onFade: (entering: boolean) => void;
}
export function RangeBar({ edl, range, trackId, onDelete, onSilence, onGain, onFade }: RangeProps) {
  const total = edl.total_duration_sec, length = range.end - range.start;
  const [silence, setSilence] = useState("10"), [db, setDb] = useState("-3");
  const put = (start: number, end: number) => {
    const a = Math.max(0, Math.min(total - .05, start));
    setTools({ range: { ...range, start: a, end: Math.max(a + .05, Math.min(total, end)) } });
  };
  const amount = (text: string) => Number(text.replace(",", ".").replace("−", "-"));
  return <div className="tl-tools tl-range" role="toolbar" aria-label="Intervalo de tempo">
    <label>Início <ClockField label="Início do intervalo" value={range.start} onChange={v => put(v, Math.max(range.end, v + .05))} /></label>
    <label>Fim <ClockField label="Fim do intervalo" value={range.end} onChange={v => put(Math.min(range.start, Math.max(0, v - .05)), v)} /></label>
    <label>Duração <ClockField label="Duração do intervalo" value={length} onChange={v => put(range.start, range.start + v)} /></label>
    <select aria-label="Faixas do intervalo" value={range.tracks ? "some" : "all"} onChange={e => setTools({ range: { ...range, tracks: e.target.value === "all" ? undefined : range.tracks ?? (trackId ? [trackId] : undefined) } })}>
      <option value="all">Todas as faixas</option>
      <option value="some" disabled={!range.tracks && !trackId}>{range.tracks && range.tracks.length > 1 ? `${range.tracks.length} faixas` : "Só esta faixa"}</option>
    </select>
    <button title={hint("Apaga e deixa o vazio", "delete")} onClick={() => onDelete(false)}>Apagar</button>
    <button title={hint("Apaga e puxa o que vem depois", "rippleDelete")} onClick={() => onDelete(true)}>Apagar e puxar</button>
    <span><input aria-label="Segundos de silêncio" inputMode="decimal" value={silence} onChange={e => setSilence(e.target.value)} />
      <button disabled={!(amount(silence) > 0)} title="Abre espaço no início do intervalo e empurra o resto" onClick={() => onSilence(amount(silence))}>s · Inserir silêncio</button></span>
    <span><input aria-label="Ganho em dB" inputMode="decimal" value={db} onChange={e => setDb(e.target.value)} />
      <button disabled={!amount(db) || Math.abs(amount(db)) > 60} onClick={() => onGain(amount(db))}>dB · Aplicar</button></span>
    <button onClick={() => onFade(true)}>Fade in</button><button onClick={() => onFade(false)}>Fade out</button>
    <button aria-label="Fechar o intervalo" title={hint("Tirar a seleção", "deselect")} onClick={() => setTools({ range: null })}>×</button>
  </div>;
}

interface MarksProps {
  edl: Edl; playhead: number;
  onAdd: () => void; onGo: (sec: number) => void; onDelete: (mark: Mark) => void;
  onChange: (mark: Mark, change: { time?: number; label?: string }) => void; onSwap: (mark: Mark, step: 1 | -1) => void;
}
export function MarkersPanel({ edl, playhead, onAdd, onGo, onDelete, onChange, onSwap }: MarksProps) {
  const marks = marksOf(edl), count = { act: edl.chapter_markers.length, mark: edl.user_markers?.length ?? 0 };
  const current = marks.findLastIndex(m => m.time <= playhead + .01);
  return <aside className="tl-marks" aria-label="Atos e marcadores">
    <header><b>Atos e marcadores</b><button title={hint("Marcador na agulha", "marker")} onClick={onAdd}>+ Marcador</button><button aria-label="Fechar a lista" onClick={() => setTools({ marks: false })}>×</button></header>
    <ul>{marks.map((mark, i) => <li key={`${mark.kind}${mark.index}`} aria-current={i === current || undefined} onKeyDown={e => {
      if (e.key !== "Delete" || (e.target as HTMLElement).tagName === "INPUT") return;
      e.stopPropagation(); onDelete(mark);
    }}>
      <button className="go" title="Levar a agulha até aqui" aria-label={`Ir para ${mark.label}`} onClick={() => onGo(mark.time)}>{mark.kind === "act" ? "Ato" : "◆"}</button>
      <LabelField value={mark.label} onChange={label => onChange(mark, { label })} />
      <ClockField label={`Tempo de ${mark.label}`} value={mark.time} disabled={fixedMark(mark)} onChange={time => onChange(mark, { time })} />
      <small className="tabular">{mark.end === undefined ? "" : fmtClock(mark.end - mark.time).split(".")[0]}</small>
      <button aria-label={`Subir ${mark.label}`} title="Troca o nome com o anterior" disabled={!mark.index} onClick={() => onSwap(mark, -1)}>↑</button>
      <button aria-label={`Descer ${mark.label}`} title="Troca o nome com o seguinte" disabled={mark.index === count[mark.kind] - 1} onClick={() => onSwap(mark, 1)}>↓</button>
      <button aria-label={`Apagar ${mark.label}`} title="Apagar (Del)" onClick={() => onDelete(mark)}>×</button>
    </li>)}</ul>
  </aside>;
}
function LabelField({ value, onChange }: { value: string; onChange: (label: string) => void }) {
  const [draft, setDraft] = useState(value);
  useEffect(() => setDraft(value), [value]);
  return <input aria-label="Nome" maxLength={60} value={draft} onChange={e => setDraft(e.target.value)}
    onBlur={() => { if (draft.trim() && draft !== value) onChange(draft); else setDraft(value); }}
    onKeyDown={e => { if (e.key === "Enter") e.currentTarget.blur(); if (e.key === "Escape") { e.stopPropagation(); setDraft(value); } }} />;
}
