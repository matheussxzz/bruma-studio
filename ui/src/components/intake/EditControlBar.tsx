import { useEffect, useRef, useState, type CSSProperties, type ReactNode } from "react";
import { FileMenu } from "../home/FileMenu";
import { api } from "../../ipc/api";
import { useStudio } from "../../stores/studioStore";
import { clamp, clock } from "./rainScoreModel";

type Theme = "system" | "light" | "dark";
const VOLUME_KEY = "pluvora.volume";

const svg = (path: ReactNode, size = 16) => <svg width={size} height={size} viewBox="0 0 24 24" fill="currentColor" aria-hidden="true">{path}</svg>;
const icons = {
  prev: svg(<><rect x="4" y="5" width="2.6" height="14" rx="1" /><path d="M20 6.2v11.6a1 1 0 0 1-1.5.86L9 13a1.2 1.2 0 0 1 0-2l9.5-5.66A1 1 0 0 1 20 6.2z" /></>),
  next: svg(<><rect x="17.4" y="5" width="2.6" height="14" rx="1" /><path d="M4 6.2v11.6a1 1 0 0 0 1.5.86L15 13a1.2 1.2 0 0 0 0-2L5.5 5.34A1 1 0 0 0 4 6.2z" /></>),
  play: svg(<path d="M7 4.7v14.6a1.2 1.2 0 0 0 1.8 1l11.6-7.3a1.2 1.2 0 0 0 0-2L8.8 3.7A1.2 1.2 0 0 0 7 4.7z" />, 18),
  pause: svg(<><rect x="6" y="4" width="4.2" height="16" rx="1.4" /><rect x="13.8" y="4" width="4.2" height="16" rx="1.4" /></>, 18),
  undo: <svg width="17" height="17" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true"><path d="M9 14 4 9l5-5" /><path d="M4 9h10.5a5.5 5.5 0 0 1 0 11H11" /></svg>,
  redo: <svg width="17" height="17" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true"><path d="m15 14 5-5-5-5" /><path d="M20 9H9.5a5.5 5.5 0 0 0 0 11H13" /></svg>,
  back: <svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2.2" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true"><path d="m15 18-6-6 6-6" /></svg>,
  more: svg(<><circle cx="5.5" cy="12" r="1.7" /><circle cx="12" cy="12" r="1.7" /><circle cx="18.5" cy="12" r="1.7" /></>),
};

/** Medidor estéreo da saída, lido direto do medidor ao vivo do estúdio. */
function MasterMeter() {
  const meter = useStudio(state => state.liveMeter);
  const db = (linear: number) => linear > 0 ? 20 * Math.log10(linear) : -Infinity;
  const peak = Math.max(db(meter.peakL), db(meter.peakR));
  return <div className="pv-meter" role="meter" aria-label="Nível de saída" aria-valuemin={-60} aria-valuemax={0}
    aria-valuenow={Number.isFinite(peak) ? clamp(peak, -60, 0) : -60}>
    <div className="pv-meter-bars" aria-hidden="true">
      {[meter.peakL, meter.peakR].map((linear, index) => <span key={index}><i style={{ transform: `scaleX(${clamp((db(linear) + 60) / 60, 0, 1)})` }} /></span>)}
    </div>
    <output className="pv-mono">{Number.isFinite(peak) ? peak.toFixed(0) : "−∞"} dB</output>
  </div>;
}

function parseTimecode(raw: string): number | null {
  const clean = raw.trim();
  if (!clean) return null;
  if (/^\d+(\.\d+)?$/.test(clean)) return Number(clean);
  const parts = clean.split(":").map((part) => Number(part));
  if (parts.some((n) => !Number.isFinite(n) || n < 0)) return null;
  if (parts.length === 2) return parts[0] * 60 + parts[1];
  if (parts.length === 3) return parts[0] * 3600 + parts[1] * 60 + parts[2];
  return null;
}

function Clock({ total, disabled, onSeek }: { total: number; disabled: boolean; onSeek: (seconds: number) => void }) {
  const time = useStudio(state => state.playheadSec);
  const [editing, setEditing] = useState(false);
  const [draft, setDraft] = useState("");

  const commit = () => {
    const parsed = parseTimecode(draft);
    setEditing(false);
    if (parsed !== null) onSeek(clamp(parsed, 0, Math.max(0, total)));
  };

  if (editing) {
    return (
      <input
        className="pv-clock-edit"
        aria-label="Ir para o tempo (HH:MM:SS)"
        autoFocus
        value={draft}
        onChange={(e) => setDraft(e.target.value)}
        onBlur={commit}
        onKeyDown={(e) => {
          e.stopPropagation();
          if (e.key === "Enter") commit();
          if (e.key === "Escape") setEditing(false);
        }}
      />
    );
  }

  return (
    <button
      type="button"
      className="pv-clock-btn"
      disabled={disabled}
      title="Clique para editar o tempo do cursor (HH:MM:SS)"
      onClick={() => {
        setDraft(clock(time));
        setEditing(true);
      }}
    >
      <b>{clock(time)}</b>
      <span>/ {clock(total)}</span>
    </button>
  );
}

export function EditControlBar({ title, subtitle, total, onHome, onToggle, onSeek, onExport, onUndo, onRedo, busy, theme, onTheme,
  onBackToScene, onVariation, variationLabel, variationDisabled, headphone, onHeadphone, chapters, loop, onLoop, loopDisabled, versions,
  hasProject = true }: {
  title: string; subtitle?: string; total: number; busy: boolean;
  onHome?: () => void; onToggle: () => void; onSeek: (seconds: number) => void; onExport: () => void;
  onUndo: () => void; onRedo: () => void; theme: Theme; onTheme: (theme: Theme) => void; onBackToScene: () => void;
  onVariation: () => void; variationLabel: string; variationDisabled: boolean;
  headphone: boolean; onHeadphone: () => void;
  chapters: { time_sec: number; label: string }[];
  loop: number; onLoop: (seconds: number) => void; loopDisabled: boolean;
  versions: ReactNode;
  hasProject?: boolean;
}) {
  const playing = useStudio(state => state.isPlaying);
  const buffering = useStudio(state => state.isBufferingPreview);
  const openSettings = useStudio(state => state.setSettingsOpen);
  const setDockTab = useStudio(state => state.setDockTab);
  const chatWorking = useStudio(state => state.chatWorkingProject !== null && state.chatWorkingProject === state.project?.info.project_id);
  const [menu, setMenu] = useState<"" | "pointer" | "keyboard">("");
  const [volume, setVolume] = useState(() => {
    const stored = Number(localStorage.getItem(VOLUME_KEY));
    return Number.isFinite(stored) && localStorage.getItem(VOLUME_KEY) !== null ? clamp(stored, 0, 1) : 1;
  });
  const menuRef = useRef<HTMLDivElement>(null);
  useEffect(() => {
    localStorage.setItem(VOLUME_KEY, String(volume));
    void api.nativeVolume(volume * volume).catch(() => {});
  }, [volume]);
  useEffect(() => {
    if (!menu) return;
    const close = (event: PointerEvent) => { if (!menuRef.current?.contains(event.target as Node)) setMenu(""); };
    const key = (event: KeyboardEvent) => { if (event.key === "Escape") { event.stopPropagation(); setMenu(""); } };
    window.addEventListener("pointerdown", close, true);
    window.addEventListener("keydown", key, true);
    return () => { window.removeEventListener("pointerdown", close, true); window.removeEventListener("keydown", key, true); };
  }, [menu]);

  // Anterior/próximo: capítulos quando existem, senão saltos de 10% da duração.
  const marks = [0, ...chapters.map(chapter => chapter.time_sec).filter(time => time > 0), total].sort((a, b) => a - b);
  function jump(direction: -1 | 1) {
    const now = useStudio.getState().playheadSec;
    const target = direction < 0
      ? [...marks].reverse().find(time => time < now - 1.5) ?? 0
      : marks.find(time => time > now + .5) ?? total;
    onSeek(chapters.length ? target : clamp(now + direction * total * .1, 0, total));
  }
  const item = (label: ReactNode, action: () => void, extra?: { pressed?: boolean; disabled?: boolean }) =>
    <button type="button" role="menuitem" aria-pressed={extra?.pressed} disabled={extra?.disabled}
      onClick={() => { setMenu(""); action(); }}>{label}{extra?.pressed && <span className="pv-check" aria-hidden="true">✓</span>}</button>;

  return <header className="pv-bar">
    <div className="pv-bar-left">
      <FileMenu />
      {onHome && <button type="button" className="pv-ghost pv-back" onClick={onHome} title="Voltar ao Início">{icons.back}Início</button>}
      <span className="pv-v7-badge" title="Bruma Studio v1.0.0 — Estúdio WASM Unificado"><i aria-hidden="true" />PLUVORA v1.0.0</span>
      <div className="pv-title" title={title}><strong>{title}</strong>{subtitle && <small>{subtitle}</small>}</div>
    </div>
    <div className={"pv-transport" + (!hasProject ? " is-inactive" : "")} role="group" aria-label="Transporte">
      <button type="button" className="pv-icon" aria-label="Anterior" title="Capítulo anterior" disabled={busy || !hasProject} onClick={() => jump(-1)}>{icons.prev}</button>
      <button type="button" className="pv-play" aria-label={playing ? "Pausar" : "Reproduzir"} title="Espaço" disabled={busy || buffering || !hasProject} onClick={onToggle}
        aria-busy={buffering}>{playing ? icons.pause : icons.play}</button>
      <button type="button" className="pv-icon" aria-label="Próximo" title="Próximo capítulo" disabled={busy || !hasProject} onClick={() => jump(1)}>{icons.next}</button>
      <Clock total={total} disabled={busy || !hasProject} onSeek={onSeek} />
    </div>
    <div className="pv-bar-right">
      <MasterMeter />
      <span className="pv-sep" aria-hidden="true" />
      <button type="button" className="pv-icon" aria-label="Desfazer" title="Desfazer (Ctrl+Z)" disabled={busy || !hasProject} onClick={onUndo}>{icons.undo}</button>
      <button type="button" className="pv-icon" aria-label="Refazer" title="Refazer (Ctrl+Shift+Z)" disabled={busy || !hasProject} onClick={onRedo}>{icons.redo}</button>
      <button type="button" className="pv-primary" disabled={busy || !hasProject} onClick={onExport}>Exportar</button>
      <div className="pv-menu-wrap" ref={menuRef}>
        <button type="button" className="pv-icon pv-more" aria-label="Mais opções" aria-haspopup="menu" aria-expanded={!!menu}
          onClick={event => setMenu(menu ? "" : event.detail === 0 ? "keyboard" : "pointer")}>{icons.more}</button>
        {menu && <div className="pv-menu" role="menu" data-instant={menu === "keyboard" || undefined}>
          {item("Modo fone", onHeadphone, { pressed: headphone })}
          {!!chapters.length && <label className="pv-menu-field">Capítulos
            <select value="" onChange={event => { if (event.target.value !== "") { setMenu(""); onSeek(Number(event.target.value)); } }}>
              <option value="">Ir para…</option>
              {chapters.map((chapter, index) => <option key={index} value={chapter.time_sec}>{clock(chapter.time_sec)} · {chapter.label}</option>)}
            </select></label>}
          {item(variationLabel, onVariation, { disabled: variationDisabled })}
          <label className="pv-menu-field">Looping
            <select value={loop} disabled={loopDisabled} onChange={event => onLoop(Number(event.target.value))}>
              <option value={0}>Desligado</option><option value={180}>3 min finais</option><option value={300}>5 min finais</option>
            </select></label>
          <div className="pv-menu-versions" role="group" aria-label="Versões">{versions}</div>
          <hr />
          {item(chatWorking ? "Chat Diretor · editando…" : "Chat Diretor", () => setDockTab("chat"))}
          {item("IA", () => openSettings(true, "models"))}
          {item("MCP", () => openSettings(true, "mcp"))}
          <label className="pv-menu-field">Tema
            <select value={theme} onChange={event => onTheme(event.target.value as Theme)}>
              <option value="system">Sistema</option><option value="dark">Escuro</option><option value="light">Claro</option>
            </select></label>
          <label className="pv-menu-field">Volume de escuta
            <input type="range" min={0} max={1} step={.01} value={volume} aria-label="Volume de escuta"
              style={{ "--pv-fill": `${volume * 100}%` } as CSSProperties} onChange={event => setVolume(+event.target.value)} /></label>
          <hr />
          {item("Voltar à cena", onBackToScene)}
        </div>}
      </div>
    </div>
  </header>;
}
