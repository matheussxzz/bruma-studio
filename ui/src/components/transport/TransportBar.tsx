import { useStudio } from "../../stores/studioStore";
import { SENSATIONS } from "../intake/sensations";
import { Icon } from "../apple/Icon";

function fmtHms(sec: number): string {
  const s = Math.max(0, Math.floor(sec));
  const h = Math.floor(s / 3600);
  const m = Math.floor((s % 3600) / 60);
  const r = s % 60;
  return `${String(h).padStart(2, "0")}:${String(m).padStart(2, "0")}:${String(r).padStart(2, "0")}`;
}

/** Converte amplitude linear (0..1+) para porcentagem visual do LED meter (-60 dBFS..0 dBFS). */
function ampToMeterPct(amp: number): number {
  if (!Number.isFinite(amp) || amp <= 0.001) return 0;
  const db = 20 * Math.log10(Math.min(1.2, amp));
  return Math.max(0, Math.min(100, ((db + 54) / 54) * 100));
}

interface Props {
  onTogglePlay: () => void;
  onStop: () => void;
  onJumpAndPlay: (sec: number) => void;
}

export function TransportBar({ onTogglePlay, onStop, onJumpAndPlay }: Props) {
  const {
    project,
    playheadSec,
    isPlaying,
    isBufferingPreview,
    previewLufs,
    previewTp,
    liveMeter,
    composing,
    viewStartSec,
    viewEndSec,
    setViewport,
    setScreen,
    setExportOpen,
    setSettingsOpen,
    newVariation,
    setHeadphoneMode,
  } = useStudio();
  const headphones = !!project?.edl?.headphone_binaural;
  const seed = project?.edl?.uniqueness_seed ?? project?.info.uniqueness_seed;

  const totalSec = project?.edl?.total_duration_sec ?? project?.info.duration_sec ?? 36000;
  const markers = project?.edl?.chapter_markers ?? [];

  const sensationId =
    project?.edl?.sensation ?? project?.info.sensation ?? project?.info.style_preset ?? "dormir_profundo";
  const sensMeta = SENSATIONS.find((s) => s.id === sensationId) ?? SENSATIONS[0];

  const span = Math.max(60, viewEndSec - viewStartSec);
  const zoomRatio = totalSec / span;
  const zoomLabel = zoomRatio <= 1.04 ? "100%" : `${zoomRatio.toFixed(zoomRatio >= 10 ? 0 : 1)}×`;

  const zoomIn = () => {
    const nextSpan = Math.max(60, span * 0.5);
    const center = Math.max(viewStartSec, Math.min(viewEndSec, playheadSec || (viewStartSec + viewEndSec) / 2));
    const ns = Math.max(0, Math.min(totalSec - nextSpan, center - nextSpan * 0.5));
    setViewport(ns, ns + nextSpan);
  };

  const zoomOut = () => {
    const nextSpan = Math.min(totalSec, span * 2.0);
    if (nextSpan >= totalSec * 0.96) {
      setViewport(0, totalSec);
      return;
    }
    const center = (viewStartSec + viewEndSec) * 0.5;
    const ns = Math.max(0, Math.min(totalSec - nextSpan, center - nextSpan * 0.5));
    setViewport(ns, ns + nextSpan);
  };

  const zoomReset = () => setViewport(0, totalSec);

  const lRmsPct = ampToMeterPct(liveMeter.rmsL);
  const lPeakPct = ampToMeterPct(liveMeter.peakL);
  const rRmsPct = ampToMeterPct(liveMeter.rmsR);
  const rPeakPct = ampToMeterPct(liveMeter.peakR);

  const shownLufs =
    isPlaying && liveMeter.momentaryLufs != null && liveMeter.momentaryLufs > -59
      ? liveMeter.momentaryLufs
      : previewLufs ?? project?.report?.qa_badge?.integrated_lufs ?? project?.edl?.target_lufs ?? -18.5;

  const shownTp = previewTp ?? project?.report?.qa_badge?.true_peak_dbtp ?? project?.edl?.true_peak_max_dbtp ?? -1.0;

  return (
    <>
      <header className="transport-bar">
        {/* Zona Esquerda: Voltar, Título, Pílula de Sensação, Status IA */}
        <div className="transport-zone-left">
          <button
            type="button"
            className="btn"
            onClick={() => {
              onStop();
              setScreen("intake");
            }}
          >
            <Icon name="back" size={14} /> <span className="wide-only">Projetos</span>
          </button>
          <span className="transport-title" title={project?.info.title}>
            {project?.info.title ?? "Projeto"}
          </span>
          <span className="status-pill static wide-only" style={{ flexShrink: 0 }}>
            <span className="sens-dot" style={{ background: sensMeta.color, marginLeft: 0 }} />
            {sensMeta.label}
          </span>
          {composing && (
            <span className="status-pill static" style={{ flexShrink: 0 }}>
              <span className="dot amber" /> Equipe compondo
            </span>
          )}
        </div>

        {/* Zona Central: Logic Pro Unified Dark-Glass LCD */}
        <div className="transport-lcd">
          <div className="transport-lcd-controls">
            <button type="button" className="lcd-icon-btn" onClick={() => onJumpAndPlay(0)} title="Ir para o início (Home)" aria-label="Ir para o início">
              <Icon name="rewind" size={14} />
            </button>
            <button
              type="button"
              className={`btn btn-primary btn-pill lcd-play-btn ${isPlaying ? "playing" : ""}`}
              disabled={!project?.edl || isBufferingPreview}
              onClick={onTogglePlay}
              title="Play / Pause (Espaço)"
            >
              {isBufferingPreview ? "Carregando" : isPlaying ? "Pausar" : (<><Icon name="play" size={13} /> Ouvir</>)}
            </button>
            <button type="button" className="lcd-icon-btn" onClick={onStop} title="Parar" aria-label="Parar">
              <Icon name="stop" size={14} />
            </button>
          </div>

          <div className="lcd-divider" />

          <div className="lcd-timecode mono">
            <span className="lcd-time-now">{fmtHms(playheadSec)}</span>
            <span className="lcd-time-sep"> / {fmtHms(totalSec)}</span>
          </div>
          {seed != null && (
            <span className="lcd-seed mono wide-only" title="Seed deste vídeo. Nova variação sorteia outra">
              seed {seed}
            </span>
          )}

          <div className="lcd-divider" />

          {/* Stereo L/R Peak/RMS LED Meters + Momentary LUFS */}
          <div className="lcd-meters-wrap" title="Medidor Estéreo L/R (RMS + Pico) e Momentary LUFS">
            <div className="led-meter-stack">
              <div className="led-row">
                <span className="led-ch mono">L</span>
                <div className="led-track">
                  <div className="led-rms" style={{ width: `${lRmsPct}%` }} />
                  {lPeakPct > 1 && <span className="led-peak" style={{ left: `${lPeakPct}%` }} />}
                </div>
              </div>
              <div className="led-row">
                <span className="led-ch mono">R</span>
                <div className="led-track">
                  <div className="led-rms" style={{ width: `${rRmsPct}%` }} />
                  {rPeakPct > 1 && <span className="led-peak" style={{ left: `${rPeakPct}%` }} />}
                </div>
              </div>
            </div>
            <div className="lcd-lufs mono">
              <span className="lcd-lufs-val">{shownLufs.toFixed(1)}</span>
              <span className="lcd-lufs-unit">
                LUFS · {shownTp.toFixed(1)} dBTP
              </span>
            </div>
          </div>
        </div>

        {/* Zona Direita: Zoom, Ajustes, Exportar */}
        <div className="transport-zone-right">
          <div className="zoom-pill-group" role="group" aria-label="Zoom da timeline">
            <button type="button" className="zoom-btn" onClick={zoomOut} title="Diminuir zoom">
              −
            </button>
            <button type="button" className="zoom-btn zoom-readout mono" onClick={zoomReset} title="Ver 100% do projeto">
              {zoomLabel}
            </button>
            <button type="button" className="zoom-btn" onClick={zoomIn} title="Ampliar zoom">
              +
            </button>
          </div>

          <button
            type="button"
            className={`btn btn-icon ${headphones ? "toggle-on" : ""}`}
            disabled={!project?.edl}
            onClick={() => setHeadphoneMode(!headphones)}
            title={headphones ? "Modo fone ligado (crossfeed binaural)" : "Ligar modo fone (crossfeed binaural)"}
            aria-pressed={headphones}
          >
            <Icon name="headphones" />
          </button>
          <button
            type="button"
            className="btn"
            disabled={!project?.edl || composing}
            onClick={() => newVariation()}
            title="Troca a seed e cria um vídeo totalmente novo com a mesma descrição"
          >
            <Icon name="shuffle" size={14} /> <span className="wide-only">Nova variação</span>
          </button>
          <button
            type="button"
            className="btn btn-icon"
            onClick={() => setSettingsOpen(true)}
            title="Ajustes (Ctrl+,)"
            aria-label="Ajustes"
          >
            <Icon name="settings" />
          </button>
          <button
            type="button"
            className="btn btn-primary"
            disabled={!project?.edl}
            onClick={() => setExportOpen(true)}
            title="Exportar WAV + MP3 320 kbps (Ctrl+E)"
          >
            <Icon name="export" size={14} /> <span className="wide-only">Exportar</span>
          </button>
        </div>
      </header>

      <div className="chapter-bar">
        <span style={{ fontSize: 12, color: "var(--text-muted)", flexShrink: 0 }}>Capítulos</span>
        {markers.map((m) => (
          <button
            key={`${m.label}-${m.time_sec}`}
            type="button"
            className="chip"
            onClick={() => onJumpAndPlay(m.time_sec)}
          >
            {m.label}
          </button>
        ))}
        {markers.length === 0 && (
          <span style={{ fontSize: 11, color: "var(--text-muted)" }}>
            Os capítulos aparecem quando a equipe terminar
          </span>
        )}
      </div>
    </>
  );
}
