import { useEffect, useRef, useState, type CSSProperties, type PointerEvent, type ReactNode } from "react";
import { api, toAssetSrc } from "../../ipc/api";
import type { ChapterMarker } from "../../ipc/types";
import { useStudio } from "../../stores/studioStore";

type Phase = "start" | "move" | "end";

function time(seconds: number) {
  const s = Math.max(0, Math.floor(seconds));
  const h = Math.floor(s / 3600);
  const m = Math.floor((s % 3600) / 60);
  const ss = String(s % 60).padStart(2, "0");
  return h ? `${h}:${String(m).padStart(2, "0")}:${ss}` : `${m}:${ss}`;
}

const VOLUME_KEY = "pluvora.volume";

/**
 * Player no estilo do Apple Music: capa da cena, título e capítulo, controles no centro,
 * volume à direita e a barra fina de progresso embaixo. Arrastar a barra escuta enquanto
 * move; passar o mouse mostra o tempo daquele ponto.
 */
export function RainNowPlaying({ total, chapters, onScrub, onToggle, onSeek, accent, detail }: {
  total: number;
  chapters: ChapterMarker[];
  onScrub: (seconds: number, phase: Phase) => void;
  onToggle: () => void;
  onSeek: (seconds: number) => void;
  accent?: string;
  detail?: ReactNode;
}) {
  const playhead = useStudio(state => state.playheadSec);
  const isPlaying = useStudio(state => state.isPlaying);
  const isBuffering = useStudio(state => state.isBufferingPreview);
  const info = useStudio(state => state.project?.info);
  const bar = useRef<HTMLDivElement>(null);
  const [dragging, setDragging] = useState<number | null>(null);
  const [hover, setHover] = useState<number | null>(null);
  const [artFailed, setArtFailed] = useState(false);
  const [volume, setVolume] = useState(() => {
    const saved = Number(localStorage.getItem(VOLUME_KEY));
    return Number.isFinite(saved) && localStorage.getItem(VOLUME_KEY) !== null ? saved : 1;
  });
  useEffect(() => {
    localStorage.setItem(VOLUME_KEY, String(volume));
    void api.nativeVolume(volume * volume).catch(() => {});
  }, [volume]);
  useEffect(() => setArtFailed(false), [info?.image_path]);

  const shown = dragging ?? playhead;
  const ratio = total > 0 ? Math.min(1, Math.max(0, shown / total)) : 0;
  const sorted = [...chapters].sort((a, b) => a.time_sec - b.time_sec);
  const current = [...sorted].reverse().find(chapter => chapter.time_sec <= shown + 0.5);
  const label = current?.label.replace(/^\d+h(\d+)?\s+/, "") ?? "Chuva";
  const art = !artFailed ? toAssetSrc(info?.image_path) : null;
  const active = isPlaying || isBuffering;

  const at = (clientX: number) => {
    const rect = bar.current?.getBoundingClientRect();
    if (!rect || rect.width <= 0) return 0;
    return Math.min(1, Math.max(0, (clientX - rect.left) / rect.width)) * total;
  };
  const down = (event: PointerEvent<HTMLDivElement>) => {
    if (event.button !== 0) return;
    event.currentTarget.setPointerCapture(event.pointerId);
    const sec = at(event.clientX);
    setDragging(sec);
    onScrub(sec, "start");
  };
  const move = (event: PointerEvent<HTMLDivElement>) => {
    const sec = at(event.clientX);
    setHover(sec);
    if (dragging === null || !event.currentTarget.hasPointerCapture(event.pointerId)) return;
    setDragging(sec);
    onScrub(sec, "move");
  };
  const up = (event: PointerEvent<HTMLDivElement>) => {
    if (dragging === null) return;
    const sec = event.type === "pointercancel" ? dragging : at(event.clientX);
    setDragging(null);
    onScrub(sec, "end");
  };

  const previous = () => {
    const back = [...sorted].reverse().find(chapter => chapter.time_sec < shown - 3);
    onSeek(back?.time_sec ?? 0);
  };
  const next = () => {
    const ahead = sorted.find(chapter => chapter.time_sec > shown + 0.5);
    if (ahead) onSeek(ahead.time_sec);
  };
  const tip = dragging ?? hover;

  return <div className="rain-now-playing" aria-label="Reprodução"
    style={{ "--np-accent": accent ?? "var(--rain-accent)" } as CSSProperties}>
    <div className="rain-np-track">
      <div className="rain-np-art" aria-hidden="true">
        {art ? <img src={art} alt="" onError={() => setArtFailed(true)} />
          : <svg viewBox="0 0 48 48"><path d="M14 30a8 8 0 0 1 1.2-15.9A11 11 0 0 1 36 17a6.5 6.5 0 0 1-1 13z" /><path d="M17 35l-2 5M25 35l-2 5M33 35l-2 5" fill="none" strokeWidth="2" strokeLinecap="round" /></svg>}
      </div>
      <div className="rain-np-meta">
        <strong title={info?.title}>{info?.title || "Cena sem título"}</strong>
        <span title={current?.label}>{label}</span>
      </div>
    </div>
    <div className="rain-np-buttons">
      <button type="button" aria-label="Capítulo anterior" title="Capítulo anterior" onClick={previous}>
        <svg viewBox="0 0 36 20" aria-hidden="true"><path d="M17 2v16L4 10zM32 2v16L19 10z" /></svg>
      </button>
      <button type="button" className="rain-np-play" aria-label={active ? "Pausar" : "Reproduzir"} onClick={onToggle}>
        <svg viewBox="0 0 24 28" aria-hidden="true" className={active ? "" : "rain-np-on"}><path d="M3 2.6v22.8c0 1.4 1.5 2.2 2.7 1.5l17-11.4a1.8 1.8 0 0 0 0-3L5.7 1.1C4.5.4 3 1.2 3 2.6z" /></svg>
        <svg viewBox="0 0 24 28" aria-hidden="true" className={active ? "rain-np-on" : ""}><rect x="2" y="1" width="7" height="26" rx="2.2" /><rect x="15" y="1" width="7" height="26" rx="2.2" /></svg>
      </button>
      <button type="button" aria-label="Próximo capítulo" title="Próximo capítulo" onClick={next}>
        <svg viewBox="0 0 36 20" aria-hidden="true"><path d="M4 2v16l13-8zM19 2v16l13-8z" /></svg>
      </button>
    </div>
    <div className="rain-np-side">
      {detail && <span className="rain-np-detail">{detail}</span>}
      <label className="rain-np-volume">
        <svg viewBox="0 0 20 20" aria-hidden="true"><path d="M3 7h3l4-3.5v13L6 13H3z" /></svg>
        <input type="range" min={0} max={1} step={0.01} value={volume} aria-label="Volume de escuta"
          style={{ "--np-volume": `${volume * 100}%` } as CSSProperties}
          onChange={event => setVolume(Number(event.target.value))} />
        <svg viewBox="0 0 24 20" aria-hidden="true"><path d="M3 7h3l4-3.5v13L6 13H3z" /><path d="M13.5 6.5a5 5 0 0 1 0 7M16.5 4a8.5 8.5 0 0 1 0 12" fill="none" strokeWidth="1.6" strokeLinecap="round" /></svg>
      </label>
    </div>
    <div className="rain-np-progress">
      <span className="mono">{time(shown)}</span>
      <div ref={bar} className={"rain-np-bar" + (dragging !== null ? " rain-np-bar-active" : "")}
        role="slider" tabIndex={0} aria-label="Posição do áudio" aria-valuemin={0} aria-valuemax={Math.round(total)}
        aria-valuenow={Math.round(shown)} aria-valuetext={`${time(shown)} de ${time(total)}`}
        onPointerDown={down} onPointerMove={move} onPointerUp={up} onPointerCancel={up}
        onPointerLeave={() => setHover(null)}
        onKeyDown={event => {
          const step = event.shiftKey ? 60 : 10;
          if (event.key === "ArrowLeft") onSeek(Math.max(0, playhead - step));
          else if (event.key === "ArrowRight") onSeek(Math.min(total, playhead + step));
          else return;
          event.preventDefault();
        }}>
        <div className="rain-np-rail">
          <div className="rain-np-fill" style={{ width: `${ratio * 100}%` }} />
          {sorted.map((chapter, index) => index > 0 && <span key={index} className="rain-np-tick" style={{ left: `${(chapter.time_sec / Math.max(1, total)) * 100}%` }} />)}
        </div>
        <span className="rain-np-knob" style={{ left: `${ratio * 100}%` }} />
        {tip !== null && total > 0 && <span className="rain-np-tip mono"
          style={{ left: `clamp(24px, ${(tip / total) * 100}%, calc(100% - 24px))` }}>{time(tip)}</span>}
      </div>
      <span className="mono">-{time(total - shown)}</span>
    </div>
  </div>;
}
