import { useCallback, useRef, useState } from "react";
import type { DspChain, Edl, Track } from "../../ipc/types";
import { useStudio } from "../../stores/studioStore";
import { trackAccent } from "../timeline/trackPalette";
import "./AmbientMixerDeck.css";

export interface AmbientMixerDeckProps {
  onOpenManualForTrack?: (trackId: string) => void;
  onOpenExport?: () => void;
  collapsed?: boolean;
  onToggleCollapse?: () => void;
}

const MIN_GAIN_DB = -48;
const MAX_GAIN_DB = 12;
const GAIN_SPAN = MAX_GAIN_DB - MIN_GAIN_DB;
const GAIN_TICKS = [12, 0, -12, -24, -48] as const;

function clamp(v: number, lo: number, hi: number): number {
  return Math.max(lo, Math.min(hi, v));
}

function quantizeGain(db: number): number {
  const clamped = clamp(db, MIN_GAIN_DB, MAX_GAIN_DB);
  return Math.round(clamped * 2) / 2;
}

function quantizePan(pan: number): number {
  const clamped = clamp(pan, -1, 1);
  const snapped = Math.abs(clamped) < 0.03 ? 0 : clamped;
  return Math.round(snapped * 50) / 50;
}

function gainToPct(db: number): number {
  return ((clamp(db, MIN_GAIN_DB, MAX_GAIN_DB) - MIN_GAIN_DB) / GAIN_SPAN) * 100;
}

function fmtDb(db: number): string {
  if (db <= MIN_GAIN_DB + 0.05) return "-∞";
  const rounded = Math.abs(db) < 0.05 ? 0 : db;
  if (rounded > 0) return `+${rounded.toFixed(1)}`;
  if (rounded < 0) return `−${Math.abs(rounded).toFixed(1)}`;
  return "0.0";
}

function fmtPan(pan: number): string {
  if (Math.abs(pan) < 0.025) return "C";
  const pct = Math.round(Math.abs(pan) * 100);
  return pan < 0 ? `L${pct}` : `R${pct}`;
}

function ampToMeterPct(amp: number): number {
  if (!(amp > 0.0005)) return 0;
  const db = 20 * Math.log10(amp);
  return clamp(((db + 54) / 54) * 100, 0, 100);
}

function countActiveFx(dsp?: DspChain): number {
  if (!dsp || dsp.bypass_all) return 0;
  let n = 0;
  if ((dsp.occlusion_enabled ?? (dsp.window_occlusion_pct ?? 0) > 0.5) && (dsp.window_occlusion_pct ?? 0) > 0.5) n++;
  if ((dsp.reverb_enabled ?? (dsp.reverb_mix ?? 0) > 0.005) && (dsp.reverb_mix ?? 0) > 0.005) n++;
  if ((dsp.autopan_enabled ?? (dsp.wind_autopan_depth ?? 0) > 0.005) && (dsp.wind_autopan_depth ?? 0) > 0.005) n++;
  if ((dsp.warmth_enabled ?? (dsp.tape_warmth_pct ?? 0) > 0.5) && (dsp.tape_warmth_pct ?? 0) > 0.5) n++;
  if ((dsp.stereo_enabled ?? (dsp.stereo_width != null && Math.abs(dsp.stereo_width - 1) > 0.05)) && dsp.stereo_width != null && Math.abs(dsp.stereo_width - 1) > 0.05) n++;
  if (dsp.de_clicker_enabled) n++;
  const eq = dsp.eq_3band;
  if (dsp.eq_enabled !== false && eq && (Math.abs(eq.low_db ?? 0) > 0.2 || Math.abs(eq.mid_db ?? 0) > 0.2 || Math.abs(eq.high_db ?? 0) > 0.2)) n++;
  return n;
}

interface VerticalFaderProps {
  value: number;
  accent: string;
  muted: boolean;
  label: string;
  onLive: (val: number) => void;
  onCommit: (val: number) => void;
}

function VerticalFader({ value, accent, muted, label, onLive, onCommit }: VerticalFaderProps) {
  const trackRef = useRef<HTMLDivElement | null>(null);
  const dragRef = useRef<{ startVal: number; latestVal: number; active: boolean }>({
    startVal: value,
    latestVal: value,
    active: false,
  });
  const [dragging, setDragging] = useState(false);

  const valueFromClientY = (clientY: number): number => {
    const el = trackRef.current;
    if (!el) return value;
    const rect = el.getBoundingClientRect();
    const ratio = 1 - clamp((clientY - rect.top) / Math.max(1, rect.height), 0, 1);
    return quantizeGain(MIN_GAIN_DB + ratio * GAIN_SPAN);
  };

  const handlePointerDown = (e: React.PointerEvent<HTMLDivElement>) => {
    if (e.button !== 0) return;
    e.stopPropagation();
    if (e.detail >= 2) {
      e.preventDefault();
      return;
    }
    const el = trackRef.current;
    if (!el) return;
    el.setPointerCapture(e.pointerId);
    const next = valueFromClientY(e.clientY);
    dragRef.current = { startVal: value, latestVal: next, active: true };
    setDragging(true);
    if (next !== value) onLive(next);
  };

  const handlePointerMove = (e: React.PointerEvent<HTMLDivElement>) => {
    if (!dragRef.current.active) return;
    e.stopPropagation();
    const next = valueFromClientY(e.clientY);
    if (next !== dragRef.current.latestVal) {
      dragRef.current.latestVal = next;
      onLive(next);
    }
  };

  const finishDrag = (e: React.PointerEvent<HTMLDivElement>) => {
    if (!dragRef.current.active) return;
    e.stopPropagation();
    const { startVal, latestVal } = dragRef.current;
    dragRef.current.active = false;
    setDragging(false);
    try {
      if (trackRef.current?.hasPointerCapture(e.pointerId)) {
        trackRef.current.releasePointerCapture(e.pointerId);
      }
    } catch {
      // pointer capture already released
    }
    if (latestVal !== startVal) {
      onCommit(latestVal);
    }
  };

  const handleDoubleClick = (e: React.MouseEvent<HTMLDivElement>) => {
    e.stopPropagation();
    if (value !== 0) {
      onLive(0);
      onCommit(0);
    }
  };

  const handleKeyDown = (e: React.KeyboardEvent<HTMLDivElement>) => {
    const step = e.shiftKey ? 3 : 0.5;
    let next: number | null = null;
    if (e.key === "ArrowUp" || e.key === "ArrowRight") next = quantizeGain(value + step);
    else if (e.key === "ArrowDown" || e.key === "ArrowLeft") next = quantizeGain(value - step);
    else if (e.key === "Home") next = MIN_GAIN_DB;
    else if (e.key === "End") next = MAX_GAIN_DB;
    else if (e.key === "0" || e.key === "Backspace" || e.key === "Delete") next = 0;
    if (next !== null) {
      e.preventDefault();
      e.stopPropagation();
      if (next !== value) {
        onLive(next);
        onCommit(next);
      }
    }
  };

  const pct = gainToPct(value);
  const zeroPct = gainToPct(0);

  return (
    <div className={`amx-fader-wrap${dragging ? " is-dragging" : ""}${muted ? " is-muted" : ""}`}>
      <div className="amx-scale" aria-hidden="true">
        {GAIN_TICKS.map((tick) => (
          <span
            key={tick}
            className={`amx-scale-tick${tick === 0 ? " is-unity" : ""}`}
            style={{ bottom: `${gainToPct(tick)}%` }}
          >
            {tick > 0 ? `+${tick}` : tick}
          </span>
        ))}
      </div>

      <div
        ref={trackRef}
        className="amx-fader-hit"
        role="slider"
        tabIndex={0}
        aria-label={`Volume da faixa ${label}`}
        aria-orientation="vertical"
        aria-valuemin={MIN_GAIN_DB}
        aria-valuemax={MAX_GAIN_DB}
        aria-valuenow={value}
        aria-valuetext={`${fmtDb(value)} dB`}
        title="Arraste para ajustar ganho · Duplo-clique volta para 0 dB"
        onClick={(e) => e.stopPropagation()}
        onPointerDown={handlePointerDown}
        onPointerMove={handlePointerMove}
        onPointerUp={finishDrag}
        onPointerCancel={finishDrag}
        onDoubleClick={handleDoubleClick}
        onKeyDown={handleKeyDown}
      >
        <div className="amx-fader-rail">
          <span className="amx-fader-unity-mark" style={{ bottom: `${zeroPct}%` }} />
          <div
            className="amx-fader-fill"
            style={{
              height: `${pct}%`,
              background: muted ? "var(--amx-dim)" : accent,
            }}
          />
        </div>
        <div
          className="amx-fader-cap"
          style={{
            bottom: `${pct}%`,
            borderColor: dragging ? "var(--amx-accent)" : undefined,
          }}
        >
          <span
            className="amx-fader-cap-line"
            style={{ background: muted ? "var(--amx-dim)" : accent }}
          />
        </div>
      </div>
    </div>
  );
}

interface MiniPanProps {
  value: number;
  label: string;
  onLive: (val: number) => void;
  onCommit: (val: number) => void;
}

function MiniPan({ value, label, onLive, onCommit }: MiniPanProps) {
  const barRef = useRef<HTMLDivElement | null>(null);
  const dragRef = useRef<{ startVal: number; latestVal: number; active: boolean }>({
    startVal: value,
    latestVal: value,
    active: false,
  });

  const panFromClientX = (clientX: number): number => {
    const el = barRef.current;
    if (!el) return value;
    const rect = el.getBoundingClientRect();
    const norm = clamp((clientX - rect.left) / Math.max(1, rect.width), 0, 1);
    return quantizePan(norm * 2 - 1);
  };

  const handlePointerDown = (e: React.PointerEvent<HTMLDivElement>) => {
    if (e.button !== 0) return;
    e.stopPropagation();
    if (e.detail >= 2) {
      e.preventDefault();
      return;
    }
    const el = barRef.current;
    if (!el) return;
    el.setPointerCapture(e.pointerId);
    const next = panFromClientX(e.clientX);
    dragRef.current = { startVal: value, latestVal: next, active: true };
    if (next !== value) onLive(next);
  };

  const handlePointerMove = (e: React.PointerEvent<HTMLDivElement>) => {
    if (!dragRef.current.active) return;
    e.stopPropagation();
    const next = panFromClientX(e.clientX);
    if (next !== dragRef.current.latestVal) {
      dragRef.current.latestVal = next;
      onLive(next);
    }
  };

  const finishDrag = (e: React.PointerEvent<HTMLDivElement>) => {
    if (!dragRef.current.active) return;
    e.stopPropagation();
    const { startVal, latestVal } = dragRef.current;
    dragRef.current.active = false;
    try {
      if (barRef.current?.hasPointerCapture(e.pointerId)) {
        barRef.current.releasePointerCapture(e.pointerId);
      }
    } catch {
      // ignore
    }
    if (latestVal !== startVal) onCommit(latestVal);
  };

  const handleDoubleClick = (e: React.MouseEvent<HTMLDivElement>) => {
    e.stopPropagation();
    if (value !== 0) {
      onLive(0);
      onCommit(0);
    }
  };

  const clamped = clamp(value, -1, 1);
  const leftPct = clamped < 0 ? (1 + clamped) * 50 : 50;
  const widthPct = Math.abs(clamped) * 50;

  return (
    <div
      ref={barRef}
      className="amx-pan"
      role="slider"
      tabIndex={0}
      aria-label={`Pan da faixa ${label}`}
      aria-valuemin={-100}
      aria-valuemax={100}
      aria-valuenow={Math.round(clamped * 100)}
      aria-valuetext={fmtPan(clamped)}
      title="Arraste horizontalmente para pan · Duplo-clique centraliza (C)"
      onClick={(e) => e.stopPropagation()}
      onPointerDown={handlePointerDown}
      onPointerMove={handlePointerMove}
      onPointerUp={finishDrag}
      onPointerCancel={finishDrag}
      onDoubleClick={handleDoubleClick}
      onKeyDown={(e) => {
        let next: number | null = null;
        if (e.key === "ArrowLeft") next = quantizePan(clamped - 0.05);
        else if (e.key === "ArrowRight") next = quantizePan(clamped + 0.05);
        else if (e.key === "0" || e.key === "Backspace") next = 0;
        if (next !== null) {
          e.preventDefault();
          e.stopPropagation();
          if (next !== clamped) {
            onLive(next);
            onCommit(next);
          }
        }
      }}
    >
      <span className="amx-pan-label">PAN</span>
      <div className="amx-pan-track">
        <span className="amx-pan-center" />
        <span className="amx-pan-fill" style={{ left: `${leftPct}%`, width: `${widthPct}%` }} />
        <span className="amx-pan-dot" style={{ left: `${(clamped + 1) * 50}%` }} />
      </div>
      <output className="amx-pan-val">{fmtPan(clamped)}</output>
    </div>
  );
}

export function AmbientMixerDeck({
  onOpenManualForTrack,
  onOpenExport,
  collapsed,
  onToggleCollapse,
}: AmbientMixerDeckProps) {
  const {
    project,
    selectedTrackId,
    selectItem,
    liveMeter,
    previewLufs,
    previewTp,
    isPlaying,
    liveUpdateEdl,
    commitEdl,
  } = useStudio();

  const [internalCollapsed, setInternalCollapsed] = useState(false);
  const isCollapsed = collapsed ?? internalCollapsed;
  const toggleCollapse = useCallback(() => {
    if (onToggleCollapse) onToggleCollapse();
    else setInternalCollapsed((prev) => !prev);
  }, [onToggleCollapse]);

  const edl = project?.edl ?? null;
  const tracks = edl?.tracks ?? [];
  const soloCount = tracks.filter((t) => !!t.solo).length;
  const muteCount = tracks.filter((t) => !!t.mute).length;

  const updateTrack = useCallback(
    (trackId: string, updater: (t: Track) => Track, commit: boolean) => {
      const current = useStudio.getState().project?.edl;
      if (!current) return;
      const next: Edl = {
        ...current,
        tracks: current.tracks.map((t) => (t.id === trackId ? updater(t) : t)),
      };
      if (commit) {
        void commitEdl(next).catch(() => {});
      } else {
        liveUpdateEdl(next);
      }
    },
    [commitEdl, liveUpdateEdl]
  );

  const clearSolos = useCallback(() => {
    const current = useStudio.getState().project?.edl;
    if (!current) return;
    const hasSolo = current.tracks.some((t) => t.solo);
    if (!hasSolo) return;
    const next: Edl = {
      ...current,
      tracks: current.tracks.map((t) => (t.solo ? { ...t, solo: false } : t)),
    };
    void commitEdl(next).catch(() => {});
  }, [commitEdl]);

  const selectTrack = useCallback(
    (track: Track) => {
      selectItem(track.id, track.segments[0]?.segment_id ?? null);
    },
    [selectItem]
  );

  const rmsLPct = ampToMeterPct(liveMeter.rmsL);
  const rmsRPct = ampToMeterPct(liveMeter.rmsR);
  const peakLPct = ampToMeterPct(liveMeter.peakL);
  const peakRPct = ampToMeterPct(liveMeter.peakR);

  const displayLufs =
    isPlaying && liveMeter.momentaryLufs !== null && Number.isFinite(liveMeter.momentaryLufs)
      ? liveMeter.momentaryLufs
      : previewLufs;

  const tpHot = previewTp !== null && previewTp > -1.0;

  if (isCollapsed) {
    return (
      <section className="amx-deck is-collapsed" aria-label="Mixer de canais (recolhido)">
        <div className="amx-collapsed-bar">
          <div className="amx-collapsed-left">
            <button
              type="button"
              className="amx-collapse-btn"
              onClick={toggleCollapse}
              aria-expanded={false}
              title="Expandir mixer de canais"
            >
              <span className="amx-chevron">▴</span>
              <span className="amx-title">MIX</span>
            </button>
            <span className="amx-pill">
              {tracks.length} {tracks.length === 1 ? "faixa" : "faixas"}
            </span>
            <span className={`amx-pill${soloCount > 0 ? " is-solo" : ""}`}>
              Solo: {soloCount}
            </span>
            {soloCount > 0 && (
              <button type="button" className="amx-clear-btn" onClick={clearSolos}>
                Limpar
              </button>
            )}
          </div>

          <div className="amx-collapsed-right">
            <div className="amx-mini-vu" aria-label="Medidor estéreo master">
              <div className="amx-mini-vu-row">
                <span>L</span>
                <div className="amx-mini-vu-track">
                  <div className="amx-mini-vu-fill" style={{ width: `${rmsLPct}%` }} />
                  {peakLPct > 1 && <span className="amx-mini-vu-peak" style={{ left: `${peakLPct}%` }} />}
                </div>
              </div>
              <div className="amx-mini-vu-row">
                <span>R</span>
                <div className="amx-mini-vu-track">
                  <div className="amx-mini-vu-fill" style={{ width: `${rmsRPct}%` }} />
                  {peakRPct > 1 && <span className="amx-mini-vu-peak" style={{ left: `${peakRPct}%` }} />}
                </div>
              </div>
            </div>
            <span className="amx-collapsed-metric">
              {displayLufs !== null ? `${displayLufs.toFixed(1)} LUFS` : "— LUFS"}
            </span>
            <span className={`amx-collapsed-metric${tpHot ? " is-hot" : ""}`}>
              {previewTp !== null ? `${previewTp.toFixed(1)} TP` : "— TP"}
            </span>
            {onOpenExport && (
              <button
                type="button"
                className="amx-export-btn amx-export-btn--sm"
                onClick={onOpenExport}
                disabled={!edl}
              >
                Exportar
              </button>
            )}
          </div>
        </div>
      </section>
    );
  }

  return (
    <section className="amx-deck" aria-label="Mixer de canais">
      {/* Left compact summary card */}
      <aside className="amx-summary">
        <div className="amx-summary-head">
          <span className="amx-title">MIX</span>
          <button
            type="button"
            className="amx-icon-toggle"
            onClick={toggleCollapse}
            aria-expanded={true}
            title="Recolher mixer"
            aria-label="Recolher mixer"
          >
            ▾
          </button>
        </div>

        <div className="amx-summary-row">
          <span className="amx-summary-k">Camadas</span>
          <strong className="amx-summary-v">
            {tracks.length} {tracks.length === 1 ? "faixa" : "faixas"}
          </strong>
        </div>

        <div className="amx-summary-row amx-summary-row--solo">
          <span className={`amx-summary-k${soloCount > 0 ? " is-solo" : ""}`}>
            Solo: <b>{soloCount}</b>
          </span>
          <button
            type="button"
            className="amx-clear-btn"
            disabled={soloCount === 0}
            onClick={clearSolos}
            title="Desativar solo em todas as faixas"
          >
            Limpar
          </button>
        </div>

        <div className="amx-summary-row">
          <span className="amx-summary-k">Mudo</span>
          <span className="amx-summary-v">{muteCount}</span>
        </div>

        <div className="amx-summary-foot">
          <span>{edl ? `${(edl.sample_rate / 1000).toFixed(1)} kHz` : "— kHz"}</span>
          <span>{edl ? `${edl.target_lufs.toFixed(0)} LUFS` : "—"}</span>
        </div>
      </aside>

      {/* Scrollable channel strips */}
      <div className="amx-strips" role="list" aria-label="Canais da mixagem">
        {tracks.length === 0 ? (
          <div className="amx-empty">
            <span>Nenhuma camada na timeline</span>
          </div>
        ) : (
          tracks.map((track, idx) => {
            const accent = trackAccent(idx);
            const isSelected = track.id === selectedTrackId;
            const isMuted = !!track.mute;
            const isSolo = !!track.solo;
            const dimmedBySolo = soloCount > 0 && !isSolo;
            const fxCount = countActiveFx(track.dsp_chain);
            const numLabel = String(idx + 1).padStart(2, "0");
            const clipCount = track.segments.length;

            return (
              <div
                key={track.id}
                role="listitem"
                className={
                  `amx-strip` +
                  (isSelected ? " is-selected" : "") +
                  (isMuted ? " is-muted" : "") +
                  (dimmedBySolo ? " is-quiet" : "")
                }
                onClick={() => selectTrack(track)}
              >
                <div className="amx-strip-accent" style={{ background: accent }} />

                <div className="amx-strip-head" title={`${numLabel} · ${track.name}`}>
                  <span
                    className="amx-strip-num"
                    style={{
                      color: isMuted ? "var(--amx-dim)" : accent,
                      borderColor: isMuted ? "var(--amx-border)" : `${accent}55`,
                    }}
                  >
                    {numLabel}
                  </span>
                  <span className="amx-strip-name">{track.name}</span>
                </div>

                <div className="amx-strip-sub">
                  <span>
                    {clipCount} {clipCount === 1 ? "clipe" : "clipes"}
                  </span>
                  {fxCount > 0 && (
                    <span className="amx-strip-fx-dot" title={`${fxCount} efeito(s) ativo(s)`}>
                      {fxCount} FX
                    </span>
                  )}
                </div>

                <div className="amx-strip-fader-area">
                  <VerticalFader
                    value={track.gain_db}
                    accent={accent}
                    muted={isMuted || dimmedBySolo}
                    label={track.name}
                    onLive={(val) => updateTrack(track.id, (tr) => ({ ...tr, gain_db: val }), false)}
                    onCommit={(val) => updateTrack(track.id, (tr) => ({ ...tr, gain_db: val }), true)}
                  />
                </div>

                <div className="amx-strip-db" title="Ganho da faixa (dB)">
                  <output>{fmtDb(track.gain_db)}</output>
                  <span>dB</span>
                </div>

                <MiniPan
                  value={track.pan}
                  label={track.name}
                  onLive={(val) => updateTrack(track.id, (tr) => ({ ...tr, pan: val }), false)}
                  onCommit={(val) => updateTrack(track.id, (tr) => ({ ...tr, pan: val }), true)}
                />

                <div className="amx-strip-actions">
                  <button
                    type="button"
                    className={`amx-ch-btn amx-ch-btn--num${!isMuted ? " is-on" : " is-muted"}`}
                    aria-pressed={!isMuted}
                    title={isMuted ? `Ativar faixa ${idx + 1} (desmutar)` : `Mutar faixa ${idx + 1}`}
                    onClick={(e) => {
                      e.stopPropagation();
                      updateTrack(track.id, (tr) => ({ ...tr, mute: !tr.mute }), true);
                    }}
                  >
                    {idx + 1}
                  </button>
                  <button
                    type="button"
                    className={`amx-ch-btn amx-ch-btn--solo${isSolo ? " is-on" : ""}`}
                    aria-pressed={isSolo}
                    title={isSolo ? "Desativar Solo" : "Solar faixa"}
                    onClick={(e) => {
                      e.stopPropagation();
                      updateTrack(track.id, (tr) => ({ ...tr, solo: !tr.solo }), true);
                    }}
                  >
                    S
                  </button>
                </div>

                <button
                  type="button"
                  className="amx-strip-manual"
                  title="Abrir painel Manual / EQ desta faixa"
                  onClick={(e) => {
                    e.stopPropagation();
                    selectTrack(track);
                    onOpenManualForTrack?.(track.id);
                  }}
                >
                  <span>EQ / Manual</span>
                  <span className="amx-arrow" aria-hidden="true">▸</span>
                </button>
              </div>
            );
          })
        )}
      </div>

      {/* Pinned right Master strip */}
      <aside className="amx-master" aria-label="Master">
        <div className="amx-strip-accent amx-strip-accent--master" />
        <div className="amx-master-head">
          <span className={`amx-master-dot${isPlaying ? " is-playing" : ""}`} />
          <span className="amx-master-title">MASTER</span>
          <span className="amx-master-ch">ST</span>
        </div>

        <div className="amx-master-meters">
          <div className="amx-vu-scale" aria-hidden="true">
            <span>0</span>
            <span>−12</span>
            <span>−24</span>
            <span>−48</span>
          </div>

          <div className="amx-vu-col" title={`Canal Esquerdo · RMS ${(liveMeter.rmsL * 100).toFixed(0)}%`}>
            <div className="amx-vu-bar">
              <div className="amx-vu-fill" style={{ height: `${rmsLPct}%` }} />
              {peakLPct > 1 && <span className="amx-vu-peak" style={{ bottom: `${peakLPct}%` }} />}
            </div>
            <span className="amx-vu-ch">L</span>
          </div>

          <div className="amx-vu-col" title={`Canal Direito · RMS ${(liveMeter.rmsR * 100).toFixed(0)}%`}>
            <div className="amx-vu-bar">
              <div className="amx-vu-fill" style={{ height: `${rmsRPct}%` }} />
              {peakRPct > 1 && <span className="amx-vu-peak" style={{ bottom: `${peakRPct}%` }} />}
            </div>
            <span className="amx-vu-ch">R</span>
          </div>

          <div className="amx-master-stats">
            <div className="amx-stat">
              <span className="amx-stat-k">LUFS</span>
              <output className="amx-stat-v">
                {displayLufs !== null ? displayLufs.toFixed(1) : "—"}
              </output>
            </div>
            <div className="amx-stat">
              <span className="amx-stat-k">TP</span>
              <output className={`amx-stat-v${tpHot ? " is-hot" : ""}`}>
                {previewTp !== null ? `${previewTp.toFixed(1)}` : "—"}
              </output>
            </div>
            <div className="amx-stat">
              <span className="amx-stat-k">ALVO</span>
              <output className="amx-stat-v amx-stat-v--dim">
                {edl ? `${edl.target_lufs.toFixed(0)}` : "—"}
              </output>
            </div>
          </div>
        </div>

        <div className="amx-master-foot">
          <button
            type="button"
            className="amx-export-btn"
            disabled={!edl || !onOpenExport}
            onClick={() => onOpenExport?.()}
            title="Exportar mixagem final"
          >
            Exportar
          </button>
        </div>
      </aside>
    </section>
  );
}
