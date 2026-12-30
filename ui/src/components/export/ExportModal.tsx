import { isBlocked, verdictLabel } from "../../originality";
import {useShallow} from "zustand/react/shallow";

import { useEffect, useRef, useState } from "react";
import { open } from "@tauri-apps/plugin-dialog";
import { api, isTauri } from "../../ipc/api";
import { useStudio } from "../../stores/studioStore";
import type { ExportEstimate, ExportOptions, OriginalityReport } from "../../ipc/types";
import { AppleSegmented } from "../apple/AppleSegmented";
import { AppleSwitch } from "../apple/AppleSwitch";

const pct1 = (value = 0) => value.toLocaleString("pt-BR", { minimumFractionDigits: 1, maximumFractionDigits: 1 }) + "%";
const clock = (sec: number) => new Date(sec * 1000).toISOString().slice(11, 19);

function fmtBytes(b: number): string {
  if (b >= 1e9) return `${(b / 1e9).toFixed(2)} GB`;
  if (b >= 1e6) return `${(b / 1e6).toFixed(1)} MB`;
  return `${Math.round(b / 1e3)} KB`;
}

interface Props {
  stop:()=>void;
  onJumpAndPlay: (sec: number) => void;
}

export function ExportModal({ onJumpAndPlay,stop }: Props) {
  const {
    project,
    exportOpen,
    exportProgress,
    exportDone,
    exportError,
    setExportOpen,
    setExportProgress,
    setExportDone,
    setExportError,
    newVariation,
  } = useStudio(useShallow(s => ({
    project: s.project, exportOpen: s.exportOpen, exportProgress: s.exportProgress,
    exportDone: s.exportDone, exportError: s.exportError, setExportOpen: s.setExportOpen,
    setExportProgress: s.setExportProgress, setExportDone: s.setExportDone, setExportError: s.setExportError, newVariation: s.newVariation,
  })));

  const [wav, setWav] = useState(true);
  const [mp3, setMp3] = useState(true);
  const [m4a, setM4a] = useState(true);
  const [bitDepth, setBitDepth] = useState<16 | 24>(24);
  const [sampleRate, setSampleRate] = useState<44100 | 48000>(48000);
  const [estimate, setEstimate] = useState<ExportEstimate | null>(null);
  const [rendering, setRendering] = useState(false);
  // null enquanto confere; texto quando a conferência falhou.
  const [originality, setOriginality] = useState<OriginalityReport | string | null>(null);
  const [copiedChapters, setCopiedChapters] = useState(false);
  const copyTimerRef = useRef<number | null>(null);

  // v5: pasta escolhida só para esta exportação (vazio = pasta padrão dos Ajustes)
  const [outputDir, setOutputDir] = useState<string | null>(null);
  const projectDir = project?.info.export_dir;
  const [copySources, setCopySources] = useState(!!projectDir);
  const opts: ExportOptions = { wav, mp3, m4a, bit_depth: bitDepth, sample_rate: sampleRate, output_dir: outputDir, copy_sources: copySources };

  const pickOutputDir = async () => {
    if (!isTauri()) return;
    try {
      const dir = await open({ directory: true, multiple: false, defaultPath: estimate?.output_dir });
      if (typeof dir === "string") setOutputDir(dir);
    } catch (cause) {
      setExportError(String(cause));
    }
  };

  // Pasta escolhida no Diretor: as gravações usadas vão junto, a menos que a pessoa desligue aqui.
  useEffect(() => { setCopySources(!!projectDir); }, [exportOpen, projectDir, project?.info.project_id]);

  useEffect(() => {
    return () => {
      if (copyTimerRef.current !== null) window.clearTimeout(copyTimerRef.current);
    };
  }, []);

  useEffect(() => {
    if (!exportOpen) {
      setCopiedChapters(false);
      setOutputDir(null);
      setEstimate(null);
      return;
    }
    let active=true
    setEstimate(null)
    setExportError(null)
    if (!wav && !mp3 && !m4a) return
    api.estimateExport(opts).then(v=>{if(active)setEstimate(v)}).catch(e=>{if(active)setExportError(String(e))})
    return ()=>{active=false}
  }, [exportOpen, wav, mp3, m4a, bitDepth, sampleRate, outputDir, copySources, project?.info.project_id, project?.edl?.total_duration_sec, setExportError]);

  // Mede de novo ao abrir: outro vídeo pode ter sido publicado depois do relatório.
  useEffect(() => {
    if (!exportOpen) return;
    let active = true;
    setOriginality(null);
    api.checkExportOriginality().then(v => { if (active) setOriginality(v); }).catch(e => { if (active) setOriginality(String(e)); });
    return () => { active = false; };
  }, [exportOpen, project?.info.project_id, project?.report]);

  useEffect(() => {
    if (exportDone || exportError) {
      setRendering(false);
    }
  }, [exportDone, exportError]);

  if (!exportOpen) return null;

  const bookmarks =
    project?.report?.audition_bookmarks ??
    project?.edl?.chapter_markers?.filter((m) => m.highlight_audition).map((m) => ({
      label: m.label,
      time_sec: m.time_sec,
    })) ??
    [];

  const unchecked = typeof originality === "string" ? originality : null;
  const rejected = originality && typeof originality !== "string" && isBlocked(originality) ? originality : null;
  const cleared = originality && typeof originality !== "string" && !rejected ? originality : null;
  const repeated = rejected?.repeated_excerpts ?? [];

  const swapRepeated = () => {
    stop();
    setExportError(null);
    newVariation(true).catch(cause => setExportError(String(cause)));
  };

  const start = async (confirmRepeats: boolean) => {
    if (rendering || !estimate?.ok || (!wav && !mp3 && !m4a)) return;
    stop();setExportDone(null);
    setExportError(null);
    setCopiedChapters(false);
    setExportProgress({
      stage: "calibrating",
      percent: 1,
      speed_x: 0,
      eta_sec: 0,
      message: "Enviando à fila de exportação…",
    });
    setRendering(true);
    try {
      await api.startExport(opts, confirmRepeats);
      setRendering(false);setExportProgress(null);setExportOpen(false);
    } catch (e) {
      setRendering(false);
      setExportProgress(null);
      setExportError(String(e));
    }
  };

  return (
    <div
      className="modal-backdrop shipping" data-busy={rendering}
      onMouseDown={(e) => {
        if (!rendering && e.target === e.currentTarget) {stop();setExportOpen(false)}
      }}
    >
      <div className="modal-card" role="dialog" aria-modal="true" aria-label="Central de Audição e Renderização">
        <header className="ship-head"><div><h2>Exportar áudio</h2><p>{project?.info.title}</p></div>
          <button className="btn" disabled={rendering} onClick={()=>{stop();setExportOpen(false)}}>Fechar</button></header>
        {(rejected || unchecked) && !rendering && (
          <div className="vault-box" role="alert" style={{ marginBottom: 14, borderColor: "var(--status-danger)" }}>
            <strong style={{ color: "var(--status-danger)" }}>
              {rejected ? "Originalidade reprovada: este áudio repete demais" : "Não consegui conferir a originalidade"}
            </strong>
            {unchecked && <p>{unchecked}</p>}
            {rejected && <>
              <p>
                Maior vídeo: {pct1(rejected.max_source_reuse_pct)}{rejected.closest_video && ` (${rejected.closest_video})`} · Acumulado no canal: {pct1(rejected.same_channel_cumulative_reuse_pct)} · Acumulado geral: {pct1(rejected.global_cumulative_reuse_pct)}
              </p>
              <ul>{rejected.notes.map((note, i) => <li key={i}>{note}</li>)}</ul>
              {repeated.length > 0 && (
                <details>
                  <summary>{repeated.length === 1 ? "1 trecho repetido" : `${repeated.length} trechos repetidos`}</summary>
                  <ul style={{ maxHeight: 160, overflow: "auto" }}>
                    {repeated.map(x => <li key={x.segment_id}>{clock(x.timeline_start_sec)} · {x.name} · {pct1(x.pct)} em {x.video_title}</li>)}
                  </ul>
                </details>
              )}
              <p className="field-hint">A troca cria uma nova variação do projeto. Este projeto continua como está.</p>
            </>}
            <div className="btn-row">
              {rejected && <button type="button" className="btn btn-primary" onClick={swapRepeated}>Trocar trechos repetidos automaticamente</button>}
              <button type="button" className="btn" disabled={!estimate?.ok || (!wav && !mp3 && !m4a)} onClick={() => start(true)}>
                Exportar mesmo assim (confirmar)
              </button>
            </div>
          </div>
        )}
        {!originality && !rendering && <p className="field-hint" role="status">Conferindo a originalidade…</p>}
        {cleared && !rendering && (
          <div className="vault-box" role="status" style={{ marginBottom: 14, borderColor: cleared.verdict === "aprovado" ? "var(--status-success)" : "var(--status-warning)" }}>
            <strong>Originalidade · {verdictLabel(cleared)}</strong>
            <p>
              {cleared.verdict !== "sem_historico" && <>Maior vídeo: {pct1(cleared.max_source_reuse_pct)} · Acumulado no canal: {pct1(cleared.same_channel_cumulative_reuse_pct)} · </>}
              Dentro deste vídeo: {pct1(cleared.internal_reuse_pct)}
            </p>
            {cleared.verdict !== "aprovado" && <ul>{cleared.notes.map((note, i) => <li key={i}>{note}</li>)}</ul>}
            {cleared.verdict === "alerta" && <div className="btn-row">
              <button type="button" className="btn" onClick={swapRepeated}>Trocar trechos repetidos automaticamente</button>
            </div>}
          </div>
        )}
        <div className="ship-body"><section className="listen"><h3>Prévia</h3>
        <p>{Math.round((project?.edl?.total_duration_sec??0)/60)} min · {project?.edl?.target_lufs} LUFS</p>
        <button disabled={rendering} onClick={()=>onJumpAndPlay(0)}>▶ Ouvir do início</button>
        <button disabled={rendering} onClick={stop}>■ Parar</button>
        {bookmarks.map((b,i)=><button key={i} disabled={rendering} onClick={()=>onJumpAndPlay(b.time_sec)}><time>{new Date(b.time_sec*1000).toISOString().slice(11,19)}</time>{b.label}</button>)}</section>
        <section className="delivery"><fieldset disabled={rendering}><h3>Formatos</h3>
        <div className="ship-preset">{["Todos","Master WAV","MP3 + AAC"].map((label,i)=><button key={i} aria-pressed={bitDepth===24&&sampleRate===48000&&wav===(i!==2)&&mp3===(i!==1)&&m4a===(i!==1)} onClick={()=>{setWav(i!==2);setMp3(i!==1);setM4a(i!==1);setBitDepth(24);setSampleRate(48000)}}>{label}</button>)}</div>
        {project?.info.loop_tail_seconds?<p>Loop ativo · use WAV para reprodução contínua.</p>:null}
        <div className="delivery-options">
          <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: 12 }}>
            <div className="chat-card" style={{ display: "flex", flexDirection: "column", gap: 10 }}>
              <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center", gap: 8 }}>
                <AppleSwitch
                  compact
                  label="Master WAV (RF64)"
                  checked={wav}
                  onChange={setWav}
                />
                <span className="mono" style={{ fontSize: 11, color: "#8ec8ff" }}>
                  {estimate ? fmtBytes(estimate.wav_bytes) : "—"}
                </span>
              </div>

              <div style={{ display: "flex", flexDirection: "column", gap: 7, opacity: wav ? 1 : 0.45 }}>
                <AppleSegmented
                  size="sm"
                  fullWidth
                  ariaLabel="Profundidade de Bits"
                  value={bitDepth}
                  options={[
                    { value: 24, label: "24-bit Master", disabled: !wav },
                    { value: 16, label: "16-bit Padrão", disabled: !wav },
                  ]}
                  onChange={setBitDepth}
                />
                <AppleSegmented
                  size="sm"
                  fullWidth
                  ariaLabel="Taxa de Amostragem"
                  value={sampleRate}
                  options={[
                    { value: 48000, label: "48 kHz" },
                    { value: 44100, label: "44.1 kHz" },
                  ]}
                  onChange={setSampleRate}
                />
              </div>
            </div>

            <div className="chat-card" style={{ display: "flex", flexDirection: "column", gap: 10, justifyContent: "space-between" }}>
              <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center", gap: 8 }}>
                <AppleSwitch
                  compact
                  label="MP3 320 kbps CBR"
                  checked={mp3}
                  onChange={setMp3}
                />
                <span className="mono" style={{ fontSize: 11, color: "#8ec8ff" }}>
                  {estimate ? fmtBytes(estimate.mp3_bytes) : "—"}
                </span>
              </div>
              <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center", gap: 8 }}>
                <AppleSwitch compact label="AAC 320 kbps (M4A)" checked={m4a} onChange={setM4a} />
                <span className="mono" style={{ fontSize: 11, color: "#8ec8ff" }}>
                  {estimate ? fmtBytes(estimate.m4a_bytes) : "—"}
                </span>
              </div>
              <span style={{ fontSize: 11.5, color: "var(--text-secondary)", lineHeight: 1.45 }}>
                Exportação estéreo com capítulos do YouTube
              </span>
            </div>
          </div>

          <div className="chat-card" style={{ display: "flex", justifyContent: "space-between", alignItems: "center", gap: 8, marginTop: 12 }}>
            <AppleSwitch compact label="Guardar os áudios usados" checked={copySources} onChange={setCopySources} />
            <span className="field-hint" style={{ textAlign: "right" }}>
              {copySources && estimate ? `${estimate.sources_count ?? 0} gravações · ${fmtBytes(estimate.sources_bytes ?? 0)}` : "Cópia das gravações na pasta do áudio"}
            </span>
          </div>

          <div className="export-dir-row" style={{ color: !estimate || estimate.ok ? "var(--text-secondary)" : "var(--status-danger)" }}>
            <div style={{ minWidth: 0 }}>
              <div className="field-hint">Salvar em {outputDir ? "" : projectDir ? "(pasta do projeto)" : "(pasta padrão)"}</div>
              <div className="mono export-dir-path" title={estimate?.output_dir ?? outputDir ?? undefined}>
                {estimate?.output_dir ?? outputDir}
              </div>
              <div className="field-hint" role="status">
                {!wav && !mp3 && !m4a ? "Selecione pelo menos um formato."
                  : estimate ? (estimate.ok ? "Livre: " + fmtBytes(estimate.free_bytes)
                    : "Espaço insuficiente. Necessário: " + fmtBytes(estimate.required_bytes) + " · Livre: " + fmtBytes(estimate.free_bytes))
                  : exportError ? "Escolha outra pasta para continuar." : "Verificando espaço disponível…"}
              </div>
            </div>
            <div className="btn-row">
              {outputDir && (
                <button type="button" className="btn btn-quiet" onClick={() => setOutputDir(null)}>
                  {projectDir ? "Usar a do projeto" : "Usar a padrão"}
                </button>
              )}
              <button type="button" className="btn" disabled={rendering} onClick={pickOutputDir}>
                Escolher pasta…
              </button>
            </div>
          </div>
        </div>

        </fieldset></section></div>
        {(rendering || exportProgress) && (
          <div className="vault-box" style={{ marginBottom: 14 }}>
            <div style={{ display: "flex", justifyContent: "space-between", fontSize: 12, marginBottom: 6 }}>
              <span>{exportProgress?.message ?? "Processando..."}</span>
              <span className="mono">
                {Math.round(exportProgress?.percent ?? 0)}%
                {exportProgress && exportProgress.speed_x > 0 ? ` · ${exportProgress.speed_x}x` : ""}
              </span>
            </div>
            <div className="progress-track">
              <div className="progress-fill" style={{ transform: `scaleX(${(exportProgress?.percent ?? 0) / 100})` }} />
            </div>
          </div>
        )}

        {exportError && (
          <div className="chat-card" role="alert" style={{ overflowWrap:"anywhere", borderColor: "var(--status-danger)", color: "var(--status-danger)", marginBottom: 12 }}>
            {exportError}
          </div>
        )}

        {exportDone && (
          <div className="chat-card" style={{ borderColor: "var(--status-success)", marginBottom: 12 }}>
            <strong style={{ color: "var(--status-success)" }}>
              Renderização concluída em {exportDone.elapsed_sec}s ({exportDone.integrated_lufs.toFixed(1)} LUFS ·{" "}
              {exportDone.true_peak_dbtp.toFixed(1)} dBTP)
            </strong>
            <div style={{ marginTop: 6, display: "flex", flexDirection: "column", gap: 4 }}>
              {exportDone.files.map((f) => (
                <div key={f.path} className="mono" style={{ fontSize: 11, color: "var(--text-secondary)" }}>
                  • [{f.format.toUpperCase()}] {f.path} ({fmtBytes(f.size_bytes)})
                </div>
              ))}
            </div>

            {(exportDone.chapters_text || exportDone.chapters_txt_path) && (
              <div style={{ marginTop: 12, paddingTop: 10, borderTop: "1px solid var(--border-hairline)" }}>
                <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center", gap: 8 }}>
                  <div>
                    <strong style={{ fontSize: 12, color: "var(--text-primary)" }}>
                      Capítulos para YouTube
                    </strong>
                    {exportDone.chapters_txt_path && (
                      <div className="mono" style={{ fontSize: 10.5, color: "var(--text-muted)", marginTop: 2 }}>
                        {exportDone.chapters_txt_path}
                      </div>
                    )}
                  </div>
                  {exportDone.chapters_text && (
                    <button
                      type="button"
                      className="btn"
                      onClick={async () => {
                        try {
                          await navigator.clipboard?.writeText(exportDone.chapters_text ?? "");
                          setCopiedChapters(true);
                          if (copyTimerRef.current !== null) window.clearTimeout(copyTimerRef.current);
                          copyTimerRef.current = window.setTimeout(() => setCopiedChapters(false), 2000);
                        } catch {
                          // fallback silencioso se clipboard estiver bloqueado
                        }
                      }}
                    >
                      {copiedChapters ? "Copiado" : "Copiar capítulos do YouTube"}
                    </button>
                  )}
                </div>
                {exportDone.chapters_text && (
                  <pre className="chapters-pre mono">{exportDone.chapters_text}</pre>
                )}
              </div>
            )}
          </div>
        )}

        <div style={{ display: "flex", justifyContent: "flex-end", gap: 10 }}>
          {rendering ? (
            <span className="field-hint">Acompanhe o progresso no Bruma Encoder.</span>
          ) : (
            <>
              {project?.edl?.headphone_binaural && (
                <span className="field-hint" style={{ marginRight: "auto" }}>
                  O modo fone está ligado e vai junto no arquivo final
                </span>
              )}
              {estimate && (
                <button type="button" className="btn" onClick={() => api.openPath(estimate.output_dir).catch(e=>setExportError(String(e)))}>
                  Abrir pasta
                </button>
              )}
              <button
                type="button"
                className="btn btn-primary"
                disabled={!estimate?.ok || (!wav && !mp3 && !m4a) || !originality || !!rejected || !!unchecked}
                onClick={() => start(false)}
              >
                Enviar ao Encoder{(wav || mp3 || m4a) && " (" + [wav && "WAV", mp3 && "MP3", m4a && "AAC"].filter(Boolean).join(" + ") + ")"}
              </button>
            </>
          )}
        </div>
      </div>
    </div>
  );
}


