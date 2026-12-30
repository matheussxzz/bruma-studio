import { toast, clearToastErrors } from "../../Toasts";
import { panLabel } from "../../text";
import { duplicateWithNotice } from "../timeline/duplicate";
import { setTools, useTools } from "../timeline/tools";
import { Icon, type IconName } from "../apple/Icon";
import { useEffect, useRef, useState } from "react";
import { useStudio } from "../../stores/studioStore";
import { api } from "../../ipc/api";
import type { DspChain, Edl, Track } from "../../ipc/types";
import { trackAccent as paletteAccent } from "../timeline/trackPalette";
import { continuousJoins } from "../timeline/clipEdits";
import { DSP_PRESETS, touchDsp } from "./dspPresets";
import { KeepManual } from "../../KeepManual";
import { verdictLabel } from "../../originality";
import { plural } from "../../text";
import { SleepPanel } from "../intake/SleepPanel";
import { AppleSegmented } from "../apple/AppleSegmented";
import { AppleSlider } from "../apple/AppleSlider";
import { AppleSwitch } from "../apple/AppleSwitch";
import { StudioWorkStatus } from "../apple/StudioWorkStatus";

interface SpeechRecognitionAlternativeLike {
  transcript: string;
}
interface SpeechRecognitionResultLike {
  isFinal: boolean;
  length: number;
  [index: number]: SpeechRecognitionAlternativeLike;
}
interface SpeechRecognitionEventLike {
  resultIndex: number;
  results: {
    length: number;
    [index: number]: SpeechRecognitionResultLike;
  };
}
interface SpeechRecognitionLike {
  lang: string;
  interimResults: boolean;
  continuous: boolean;
  maxAlternatives: number;
  onresult: ((ev: SpeechRecognitionEventLike) => void) | null;
  onerror: ((ev: { error?: string }) => void) | null;
  onend: (() => void) | null;
  start: () => void;
  stop: () => void;
}
type SpeechRecognitionCtor = new () => SpeechRecognitionLike;

const pct1 = (value?: number) => value == null ? "—" : value.toFixed(1).replace(".", ",") + "%";

function getSpeechCtor(): SpeechRecognitionCtor | null {
  if (typeof window === "undefined") return null;
  const w = window as unknown as {
    SpeechRecognition?: SpeechRecognitionCtor;
    webkitSpeechRecognition?: SpeechRecognitionCtor;
  };
  return w.SpeechRecognition ?? w.webkitSpeechRecognition ?? null;
}

const AGENT_NAMES: Record<string, string> = {
  revisor: "Revisor",
  diretor_criativo: "Diretor criativo",
  curador: "Curador do acervo",
  camada_base: "Camadas",
  camada_textura: "Textura e vento",
  camada_eventos: "Eventos e trovões",
  espacializador: "Espacializador",
  microeventos: "Microeventos",
  movimento_lento: "Movimento lento",
  nivelador: "Nivelador",
  auditor_originalidade: "Auditor de originalidade",
  remix_engineer: "Engenheiro de remix",
  auditor_qa: "Auditor de QA",
  claude: "Claude",
  codex: "Codex",
  gemini: "Gemini",
  user: "Você",
  system: "Sistema",
};



const TEAM: { role: string; name: string; icon: IconName; desc: string }[] = [
  { role: "revisor", name: "Revisor", icon: "eye", desc: "Resume os vídeos anteriores e o que não repetir" },
  { role: "espacializador", name: "Espacializador", icon: "move", desc: "Nova narrativa de movimento: de onde a chuva vem e para onde vai" },
  { role: "microeventos", name: "Microeventos", icon: "drop", desc: "Goteiras, madeira, pássaros, carros ao longe, raros e sem padrão" },
  { role: "movimento_lento", name: "Movimento lento", icon: "pulse", desc: "Variação espectral de 10 a 40 min para não soar em loop" },
  { role: "auditor_originalidade", name: "Auditor de originalidade", icon: "shield", desc: "Mede quanto dos trechos repete vídeos anteriores" },
  { role: "nivelador", name: "Nivelador", icon: "pulse", desc: "Mede o volume a cada 15 min e alisa saltos; checa a fase" },
];

const QUICK_CHIPS = [
  "Adicionar lareira de 0h a 3h e reduzir agudos",
  "Remover trovões e deixar mais calmo para dormir",
  "Aumentar vento às 4h30 e suavizar chiado",
  "Deixar 100% puro sem filtros",
  "Mais chuva forte entre 2h e 5h",
];

interface Props {
  onJumpAndPlay: (sec: number) => void;
  /** Toca de `start` a `end` e para (Ouvir emenda). */
  onAuditionJoin?: (start: number, end: number) => void;
  /** Seletor da gravação, mostrado sob o nome da camada. */
  header?: React.ReactNode;
  /** Edição Chuva/Espectro/Automação da camada, no topo da aba Manual. */
  editor?: React.ReactNode;
  /** Quando embutido na barra lateral unificada do Ambient Studio v7, oculta as abas internas duplicadas. */
  embeddedInSidebar?: boolean;
}

export function RightDock({ onJumpAndPlay, onAuditionJoin, header, editor, embeddedInSidebar = false }: Props) {
  const {
    project,
    dockTab,
    runAgent,
    agentBusy,
    newVariation, variationBusy,
    composing,
    selectedTrackId,
    selectedSegmentId,
    setDockTab,
    sendChat,
    chatWorkingProject,
    chatOutcome,
    liveUpdateEdl,
    commitEdl,
    undoEdl,
    selectItem,
    mergeTrackClips,
    playheadSec,
  } = useStudio();
  const setClipMsg = (message: { text: string; error: boolean } | null) => message ? toast(message.text, message) : clearToastErrors();
  const ripple = useTools(t => t.ripple);
  const [spaces, setSpaces] = useState<[string, string][]>([]);
  useEffect(() => { void api.listIrs().then(setSpaces); }, []);
  const [mergeBusy, setMergeBusy] = useState(false);

  const [dockWidth, setDockWidth] = useState(410);
  const [resizing, setResizing] = useState(false);
  const resizeOriginRef = useRef({ startX: 0, startW: 410 });

  const [input, setInput] = useState("");
  const chatBodyRef = useRef<HTMLDivElement | null>(null);
  const sending = !!project && chatWorkingProject === project.info.project_id;
  const outcome = chatOutcome?.projectId === project?.info.project_id ? chatOutcome : null;
  const [dictating, setDictating] = useState(false);
  const [speechError, setSpeechError] = useState<string | null>(null);
  const [variationError, setVariationError] = useState("");
  const recognitionRef = useRef<SpeechRecognitionLike | null>(null);
  const baseInputRef = useRef("");

  const speechSupported = Boolean(getSpeechCtor());

  useEffect(() => {
    return () => {
      recognitionRef.current?.stop();
      recognitionRef.current = null;
    };
  }, []);

  // Resizable Left Divider (340..540px) com Pointer Events + setPointerCapture
  const handleResizePointerDown = (e: React.PointerEvent<HTMLDivElement>) => {
    if (e.button !== 0) return;
    if (e.detail >= 2) {
      setDockWidth(410);
      return;
    }
    e.currentTarget.setPointerCapture(e.pointerId);
    resizeOriginRef.current = { startX: e.clientX, startW: dockWidth };
    setResizing(true);
  };

  const handleResizePointerMove = (e: React.PointerEvent<HTMLDivElement>) => {
    if (!resizing) return;
    const dx = resizeOriginRef.current.startX - e.clientX;
    const nextW = Math.max(340, Math.min(540, Math.round(resizeOriginRef.current.startW + dx)));
    setDockWidth(nextW);
  };

  const handleResizePointerUp = (e: React.PointerEvent<HTMLDivElement>) => {
    if (!resizing) return;
    setResizing(false);
    try {
      if (e.currentTarget.hasPointerCapture(e.pointerId)) {
        e.currentTarget.releasePointerCapture(e.pointerId);
      }
    } catch {
      // ignora
    }
  };

  const toggleDictation = () => {
    const Ctor = getSpeechCtor();
    if (!Ctor) return;

    if (dictating && recognitionRef.current) {
      recognitionRef.current.stop();
      setDictating(false);
      return;
    }

    setSpeechError(null);
    baseInputRef.current = input.trim();

    try {
      const rec = new Ctor();
      rec.lang = "pt-BR";
      rec.interimResults = true;
      rec.continuous = false;
      rec.maxAlternatives = 1;

      rec.onresult = (ev) => {
        let spoken = "";
        for (let i = 0; i < ev.results.length; i++) {
          spoken += ev.results[i][0]?.transcript ?? "";
        }
        const combined = [baseInputRef.current, spoken.trim()].filter(Boolean).join(" ");
        setInput(combined);
      };

      rec.onerror = (ev) => {
        setSpeechError(ev.error ? `Voz indisponível (${ev.error})` : "Erro no microfone");
        setDictating(false);
        recognitionRef.current = null;
      };

      rec.onend = () => {
        setDictating(false);
        recognitionRef.current = null;
      };

      recognitionRef.current = rec;
      setDictating(true);
      rec.start();
    } catch {
      setSpeechError("Não foi possível iniciar o ditado por voz.");
      setDictating(false);
    }
  };

  const chat = project?.chat ?? [];
  const report = project?.report ?? null;
  const edl = project?.edl ?? null;
  const lastStage = chat.at(-1)?.stage;
  const lastChatMessage = chat.at(-1)?.message;
  useEffect(() => {
    if (dockTab === "chat" && chatBodyRef.current) {
      chatBodyRef.current.scrollTop = chatBodyRef.current.scrollHeight;
    }
  }, [dockTab, chat.length, lastChatMessage, sending]);

  const handleSend = (txt?: string) => {
    const q = (txt ?? input).trim();
    if (!q || chatWorkingProject) return;
    if (!txt) setInput("");
    setSpeechError(null);
    void sendChat(q);
  };

  const selTrack = edl?.tracks.find((t) => t.id === selectedTrackId) ?? edl?.tracks[0] ?? null;
  const selSeg =
    selTrack?.segments.find((s) => s.segment_id === selectedSegmentId) ?? selTrack?.segments[0] ?? null;

  const trackAccent = selTrack
    ? paletteAccent(edl?.tracks.indexOf(selTrack) ?? 0)
    : "#0A84FF";

  const mutateEdl = (mutator: (draft: Edl) => Edl, commit: boolean) => {
    const current = useStudio.getState().project?.edl;
    if (!current || current.project_id !== edl?.project_id) return;
    const next = mutator(structuredClone(current));
    if (commit) {
      commitEdl(next).catch(cause => setClipMsg({text:String(cause),error:true}));
    } else {
      liveUpdateEdl(next);
    }
  };

  const mutateTrack = (fn: (t: Track) => void, commit: boolean) => {
    if (!selTrack) return;
    mutateEdl((d) => {
      const t = d.tracks.find((x) => x.id === selTrack.id);
      if (t) fn(t);
      return d;
    }, commit);
  };

  // Ações de camada e de clipe da timeline antiga (6.11.34), agora no Manual.
  const deleteTrack = () => {
    if (!edl || !selTrack || selTrack.role === "base_ambience") return;
    if (!window.confirm(`Excluir a camada "${selTrack.name}" deste projeto? Dá para desfazer com Ctrl+Z.`)) return;
    setClipMsg(null);
    commitEdl({ ...edl, tracks: edl.tracks.filter((t) => t.id !== selTrack.id) })
      .catch((cause) => setClipMsg({ text: String(cause), error: true }));
  };
  const mergeTrack = async () => {
    if (!selTrack || mergeBusy) return;
    setClipMsg(null);
    setMergeBusy(true);
    try {
      const merged = await mergeTrackClips(selTrack.id, []);
      selectItem(selTrack.id, merged);
      setClipMsg({ text: "Faixa mesclada num clipe só (WAV de 32 bits).", error: false });
    } catch (cause) {
      setClipMsg({ text: String(cause), error: true });
    } finally {
      setMergeBusy(false);
    }
  };
  const duplicateClip = () => {
    if (!selTrack || !selSeg) return;
    duplicateWithNotice(selTrack.id, selSeg.segment_id, (next, [id]) => {
      commitEdl(next).catch((cause) => setClipMsg({ text: String(cause), error: true }));
      selectItem(selTrack.id, id);
    });
  };
  const joins = selTrack ? continuousJoins(selTrack.segments) : [];
  const auditionJoin = () => {
    if (!onAuditionJoin || !joins.length || !edl) return;
    const related = selSeg ? joins.filter((j) => j.incomingId === selSeg.segment_id || j.outgoingId === selSeg.segment_id) : [];
    const nearest = (related.length ? related : joins)
      .reduce((a, b) => (Math.abs(a.start - playheadSec) <= Math.abs(b.start - playheadSec) ? a : b));
    onAuditionJoin(Math.max(0, nearest.start - 3), Math.min(edl.total_duration_sec, nearest.end + 3));
  };

  const mutateTrackDsp = (patch: Partial<DspChain>, commit: boolean) => {
    mutateTrack((t) => {
      t.dsp_chain = touchDsp(t.dsp_chain, patch);
    }, commit);
  };

  const toggleGlobalBypassPreview = () => {
    if (!edl) return;
    const anyActive = edl.tracks.some((t) => !t.dsp_chain?.bypass_all);
    mutateEdl((d) => {
      d.tracks = d.tracks.map((t) => ({
        ...t,
        dsp_chain: touchDsp(t.dsp_chain, { bypass_all: anyActive }),
      }));
      return d;
    }, true);
  };

  const dsp = selTrack?.dsp_chain ?? {};
  const masterBypass = Boolean(dsp.bypass_all);
  const eqEnabled = dsp.eq_enabled ?? true;
  const occlusionEnabled = dsp.occlusion_enabled ?? (dsp.window_occlusion_pct ?? 0) > 0.5;
  const reverbEnabled = dsp.reverb_enabled ?? (dsp.reverb_mix ?? 0) > 0.005;
  const stereoEnabled = dsp.stereo_enabled ?? (dsp.stereo_width != null && Math.abs(dsp.stereo_width - 1) > 0.01);
  const warmthEnabled = dsp.warmth_enabled ?? (dsp.tape_warmth_pct ?? 0) > 0.5;
  const autopanEnabled = dsp.autopan_enabled ?? (dsp.wind_autopan_depth ?? 0) > 0.005;
  const anyMasterBypass = edl?.tracks.some((t) => t.dsp_chain?.bypass_all) ?? false;

  const showDockHead = !embeddedInSidebar || (dockTab === "inspector" && (!!selTrack || !!header));

  return (
    <aside
      className={`right-dock rain-mix-dock${embeddedInSidebar ? " is-ambient-embedded" : ""}`}
      style={embeddedInSidebar ? undefined : ({ "--mix-dock-width": dockWidth + "px" } as React.CSSProperties)}
      aria-label="Edição e Chat Diretor"
    >
      {!embeddedInSidebar && (
        <div
          className={`dock-resizer ${resizing ? "active" : ""}`}
          onPointerDown={handleResizePointerDown}
          onPointerMove={handleResizePointerMove}
          onPointerUp={handleResizePointerUp}
          onPointerCancel={handleResizePointerUp}
          title="Arraste para redimensionar o painel (340–540 px · duplo-clique restaura)"
        />
      )}

      {showDockHead && (
        <div className="dock-head">
          {selTrack && <div className="pv-insp-head">
            <span className="dot" style={{ background: trackAccent }} />
            <strong title={selTrack.name}>{selTrack.name}</strong>
            <button type="button" className={`btn ab-toggle-btn ${masterBypass ? "active" : ""}`}
              onClick={() => mutateTrackDsp({ bypass_all: !masterBypass }, true)}
              title="Compara o áudio puro original (bypass total) com o DSP ativo">
              {masterBypass ? "Ouvindo o original" : "A/B original"}
            </button>
            <button type="button" className="btn pv-insp-reset" onClick={() => undoEdl()} aria-label="Desfazer" title="Desfazer">
              <Icon name="undo" size={13} />
            </button>
          </div>}
          {header}
          {!embeddedInSidebar && (
            <AppleSegmented
              fullWidth
              size="sm"
              ariaLabel="Abas do Painel Direito"
              value={dockTab}
              options={[
                { value: "inspector", label: "Manual" },
                { value: "chat", label: "Diretor" },
                { value: "team", label: "Equipe" },
                { value: "report", label: "Relatório" },
              ]}
              onChange={(t) => setDockTab(t)}
            />
          )}
        </div>
      )}

      {dockTab === "chat" && (
        <>


          {sending && (
            <StudioWorkStatus title="Editando a mixagem" detail={lastStage === "thinking" ? lastChatMessage : "Preparando o ajuste solicitado."} />
          )}
          {outcome && (
            <p className={`studio-chat-outcome${outcome.error ? " is-error" : ""}`} role={outcome.error ? "alert" : "status"}>
              {outcome.message}
            </p>
          )}
          <div className="dock-body" ref={chatBodyRef} aria-busy={sending}>
            {chat.length === 0 && (
              <div className="chat-card" style={{ color: "var(--text-secondary)" }}>
                Peça um ajuste na mistura, como “diminuir vento” ou “aumentar lareira”.
              </div>
            )}
            {chat.map((m, i) => (
              <div key={`${m.ts}-${i}`} className={`chat-card ${m.kind === "user" ? "user" : ""}`}>
                <div style={{ display: "flex", justifyContent: "space-between", marginBottom: 4 }}>
                  <strong style={{ fontSize: 12, fontWeight: 500, color: "var(--text-primary)" }}>
                    {AGENT_NAMES[m.agent_role] ?? m.agent_role}
                  </strong>
                  <span className="agent-tag">{m.stage}</span>
                </div>
                <div style={{ fontSize: 13, color: "var(--text-secondary)", lineHeight: 1.5, userSelect: "text" }}>
                  {m.message}
                </div>
                {m.diff_summary && (
                  <div style={{ marginTop: 7 }}>
                    <span className="agent-tag">{m.diff_summary}</span>
                  </div>
                )}
                {m.kind !== "user" && m.preview_jump_sec != null && (
                  <div style={{ display: "flex", gap: 6, marginTop: 8, flexWrap: "wrap" }}>
                    <button
                      type="button"
                      className="btn btn-primary"
                      style={{ padding: "4px 10px", fontSize: 11 }}
                      onClick={() => onJumpAndPlay(m.preview_jump_sec!)}
                    >
                      <Icon name="play" size={12} /> Ouvir
                    </button>
                    <button
                      type="button"
                      className={`btn ${anyMasterBypass ? "btn-ab-active" : ""}`}
                      style={{ padding: "4px 10px", fontSize: 11 }}
                      onClick={toggleGlobalBypassPreview}
                      title="Alternar entre som processado e original para comparar Antes/Depois"
                    >
                      {anyMasterBypass ? "Ouvindo o original" : "A/B original"}
                    </button>
                    <button
                      type="button"
                      className="btn"
                      style={{ padding: "4px 10px", fontSize: 11 }}
                      onClick={() => undoEdl()}
                    >
                      <Icon name="undo" size={12} /> Desfazer
                    </button>
                  </div>
                )}
              </div>
            ))}
          </div>

          <div className="dock-input">
            <div className="chips">
              {QUICK_CHIPS.map((c) => (
                <button key={c} type="button" className="chip" disabled={!!chatWorkingProject} onClick={() => handleSend(c)}>
                  {c}
                </button>
              ))}
            </div>
            {speechError && (
              <div style={{ fontSize: 10.5, color: "var(--status-warning)" }}>
                {speechError}
              </div>
            )}
            <div style={{ display: "flex", gap: 6 }}>
              <input
                className="input"
                placeholder="Peça qualquer ajuste: entrar numa cabana às 3h, mais goteiras no fim…"
                value={input}
                onChange={(e) => setInput(e.target.value)}
                onKeyDown={(e) => e.key === "Enter" && handleSend()}
              />
              <button
                type="button"
                className={`btn ${dictating ? "btn-recording" : ""}`}
                disabled={!speechSupported}
                onClick={toggleDictation}
                title={
                  !speechSupported
                    ? "Reconhecimento de voz (SpeechRecognition) não disponível nesta WebView"
                    : dictating
                    ? "Parar ditado por voz (pt-BR)"
                    : "Ditar instrução por voz (pt-BR)"
                }
                style={{ whiteSpace: "nowrap", padding: "6px 10px" }}
              >
                {dictating ? "Ouvindo" : <Icon name="mic" size={14} />}
              </button>
              <button type="button" className="btn btn-primary btn-icon" disabled={!!chatWorkingProject || !input.trim()} onClick={() => handleSend()} aria-label="Enviar">
                <Icon name="send" size={14} />
              </button>
            </div>
          </div>
        </>
      )}

      {dockTab === "team" && (
        <div className="dock-body">
          <div className="team-actions">
            <button type="button" className="btn" disabled={composing || !!agentBusy || variationBusy}
              onClick={() => { setVariationError(""); void newVariation().catch(error => setVariationError(String(error))); }}>
              <Icon name="shuffle" size={14} /> {variationBusy ? "Gerando variação…" : "Gerar nova variação"}
            </button>
            <KeepManual />
          </div>
          {variationError && <p role="alert">{variationError}</p>}
          <p className="team-desc" style={{ margin: "0 0 12px" }}>
            Cada agente trabalha sozinho sobre o projeto aberto, com o próprio sorteio. Rodar de novo gera outra versão daquela parte, sem mexer no resto. Tudo vai para o histórico e pode ser desfeito.
          </p>
          <div className="team-list">
            {TEAM.map((a) => (
              <div key={a.role} className="team-row">
                <Icon name={a.icon} size={16} />
                <div>
                  <div className="team-name">{a.name}</div>
                  <div className="team-desc">{a.desc}</div>
                </div>
                <button
                  type="button"
                  className="btn"
                  disabled={!!agentBusy || composing || !project?.edl}
                  onClick={() => runAgent(a.role)}
                >
                  {agentBusy === a.role ? "Rodando" : "Rodar"}
                </button>
              </div>
            ))}
          </div>
          {project?.edl?.creative_brief && (
            <>
              <div className="section-title" style={{ margin: "20px 0 8px" }}>Direção deste vídeo</div>
              <ul className="notes-list">
                <li className="mono">seed {project.edl.creative_brief.seed} · novidade {project.edl.creative_brief.novelty_score.toFixed(2)}</li>
                {project.edl.creative_brief.spatial_paths.map((p) => (
                  <li key={p.layer}>{p.story}</li>
                ))}
                <li>Microeventos: {project.edl.creative_brief.micro_event_kinds.join(", ").replace(/_/g, " ")}</li>
              </ul>
            </>
          )}
        </div>
      )}

      {dockTab === "inspector" && (
        <div className="dock-body">
          {!selTrack && (
            <div style={{ color: "var(--text-muted)", fontSize: 12 }}>
              Selecione uma pista na timeline para ajustar ganho, EQ, Anti-Chiado ou Remix.
            </div>
          )}

          {selTrack && editor}
          {selTrack && (
            <>
              {/* Cabeçalho + A/B Original Master + Gain / Pan */}
              <div className="plugin-card">
                <div className="plugin-card-body">
                  <AppleSlider
                    label="Ganho da Pista"
                    min={-48}
                    max={12}
                    step={0.1}
                    defaultValue={0}
                    accentColor={trackAccent}
                    value={selTrack.gain_db}
                    formatValue={(v) => `${v >= 0 ? `+${v.toFixed(1)}` : v.toFixed(1)} dB`}
                    onChange={(val) => mutateTrack((t) => { t.gain_db = val; }, false)}
                    onCommit={(val) => mutateTrack((t) => { t.gain_db = val; }, true)}
                  />

                  <AppleSlider
                    label="Pan Estéreo"
                    min={-1}
                    max={1}
                    step={0.05}
                    defaultValue={0}
                    bipolar
                    accentColor={trackAccent}
                    value={selTrack.pan}
                    formatValue={panLabel}
                    onChange={(val) => mutateTrack((t) => { t.pan = val; }, false)}
                    onCommit={(val) => mutateTrack((t) => { t.pan = val; }, true)}
                  />
                  <div className="pv-mute-solo" role="group" aria-label="Mudo e solo da faixa">
                    <button type="button" className="btn" aria-pressed={!!selTrack.mute}
                      onClick={() => mutateTrack((t) => { t.mute = !t.mute; }, true)}>Mudo</button>
                    <button type="button" className="btn" aria-pressed={!!selTrack.solo}
                      onClick={() => mutateTrack((t) => { t.solo = !t.solo; }, true)}>Ouvir só esta</button>
                  </div>
                  <div className="pv-clip-actions" role="group" aria-label="Ações da camada e do clipe">
                    <button type="button" className="btn" disabled={!selSeg}
                      title={ripple ? "Copia logo depois do clipe e empurra os seguintes." : "Copia para o próximo espaço livre da camada."} onClick={duplicateClip}>Duplicar clipe</button>
                    <button type="button" className="btn" disabled={mergeBusy || selTrack.segments.length < 2}
                      title="Junta todos os clipes da faixa num WAV de 32 bits." onClick={() => void mergeTrack()}>
                      {mergeBusy ? "Mesclando…" : "Mesclar faixa"}</button>
                    <button type="button" className="btn" disabled={!onAuditionJoin || joins.length === 0}
                      title={joins.length ? "Toca 3 s antes e depois da emenda mais perto da agulha." : "Sem emendas nesta faixa: corte um clipe para criar uma."}
                      onClick={auditionJoin}>Ouvir emenda</button>
                    <button type="button" className="btn pv-danger" disabled={selTrack.role === "base_ambience"}
                      title={selTrack.role === "base_ambience" ? "A camada base não pode ser excluída." : "Apaga esta camada do projeto."}
                      onClick={deleteTrack}>Excluir camada</button>
                  </div>
                  <label className="ripple-option"><input type="checkbox" checked={ripple} onChange={(e) => setTools({ ripple: e.target.checked })} /> Ripple: apagar, aparar e duplicar movem os clipes seguintes</label>
                </div>
              </div>

              <details className="plugin-card">
                <summary style={{ cursor: "pointer", fontSize: 12, fontWeight: 600 }}>Sono (vídeo inteiro)</summary>
                <div className="plugin-card-body" style={{ marginTop: 10 }}>
                  {edl && <SleepPanel edl={edl} onChange={(patch, commit) => mutateEdl((d) => ({ ...d, ...patch }), commit)} />}
                </div>
              </details>

              {/* Presets Rápidos de DSP */}
              <div className="plugin-card">
                <div className="plugin-card-head">
                  <span className="field-label" style={{ marginBottom: 0 }}>
                    Presets Rápidos de DSP
                  </span>
                </div>
                <div className="preset-grid">
                  {DSP_PRESETS.map((preset) => (
                    <button
                      key={preset.id}
                      type="button"
                      className="btn preset-btn"
                      onClick={() => mutateTrackDsp(preset.patch, true)}
                    >
                      {preset.label}
                    </button>
                  ))}
                </div>
              </div>

              {/* Plugin 1: EQ & Limpeza Anti-Chiado */}
              <div className={`plugin-card ${!eqEnabled || masterBypass ? "bypassed" : ""}`}>
                <div className="plugin-card-head">
                  <div style={{ display: "flex", alignItems: "center", gap: 7 }}>
                    <span className={`plugin-led ${eqEnabled && !masterBypass ? "on" : ""}`} />
                    <strong style={{ fontSize: 12 }}>EQ &amp; Limpeza Anti-Chiado</strong>
                  </div>
                  <AppleSwitch
                    compact
                    ariaLabel="Ativar EQ e Limpeza"
                    checked={eqEnabled}
                    accentColor={trackAccent}
                    disabled={masterBypass}
                    onChange={(v) => mutateTrackDsp({ eq_enabled: v }, true)}
                  />
                </div>
                <div className="plugin-card-body">
                  <AppleSlider
                    label="High-Pass"
                    min={20}
                    max={250}
                    step={2}
                    defaultValue={32}
                    accentColor={trackAccent}
                    disabled={!eqEnabled || masterBypass}
                    value={dsp.highpass_hz ?? 32}
                    formatValue={(v) => `${Math.round(v)} Hz`}
                    onChange={(v) => mutateTrackDsp({ highpass_hz: v, eq_enabled: true }, false)}
                    onCommit={(v) => mutateTrackDsp({ highpass_hz: v, eq_enabled: true }, true)}
                  />
                  <AppleSlider
                    label="Low-Pass"
                    min={2000}
                    max={20000}
                    step={200}
                    defaultValue={18500}
                    accentColor={trackAccent}
                    disabled={!eqEnabled || masterBypass}
                    value={dsp.lowpass_hz ?? 18500}
                    formatValue={(v) => (v >= 1000 ? `${(v / 1000).toFixed(1)} kHz` : `${Math.round(v)} Hz`)}
                    onChange={(v) => mutateTrackDsp({ lowpass_hz: v, eq_enabled: true }, false)}
                    onCommit={(v) => mutateTrackDsp({ lowpass_hz: v, eq_enabled: true }, true)}
                  />
                  <AppleSlider
                    label="De-Hiss Air Shelf 10kHz"
                    min={-6}
                    max={0}
                    step={0.2}
                    defaultValue={0}
                    accentColor={trackAccent}
                    disabled={!eqEnabled || masterBypass}
                    value={dsp.anti_hiss_air_shelf_db ?? 0}
                    formatValue={(v) => `${v.toFixed(1)} dB`}
                    onChange={(v) => mutateTrackDsp({ anti_hiss_air_shelf_db: v, eq_enabled: true }, false)}
                    onCommit={(v) => mutateTrackDsp({ anti_hiss_air_shelf_db: v, eq_enabled: true }, true)}
                  />

                  <div className="eq-mini-grid">
                    <AppleSlider
                      compact
                      bipolar
                      label="Graves"
                      min={-6}
                      max={6}
                      step={0.5}
                      defaultValue={0}
                      accentColor={trackAccent}
                      disabled={!eqEnabled || masterBypass}
                      value={dsp.eq_3band?.low_db ?? 0}
                      formatValue={(v) => `${v > 0 ? "+" : ""}${v.toFixed(1)} dB`}
                      onChange={(v) =>
                        mutateTrackDsp({ eq_3band: { ...(dsp.eq_3band ?? {}), low_db: v }, eq_enabled: true }, false)
                      }
                      onCommit={(v) =>
                        mutateTrackDsp({ eq_3band: { ...(dsp.eq_3band ?? {}), low_db: v }, eq_enabled: true }, true)
                      }
                    />
                    <AppleSlider
                      compact
                      bipolar
                      label="Médios"
                      min={-6}
                      max={6}
                      step={0.5}
                      defaultValue={0}
                      accentColor={trackAccent}
                      disabled={!eqEnabled || masterBypass}
                      value={dsp.eq_3band?.mid_db ?? 0}
                      formatValue={(v) => `${v > 0 ? "+" : ""}${v.toFixed(1)} dB`}
                      onChange={(v) =>
                        mutateTrackDsp({ eq_3band: { ...(dsp.eq_3band ?? {}), mid_db: v }, eq_enabled: true }, false)
                      }
                      onCommit={(v) =>
                        mutateTrackDsp({ eq_3band: { ...(dsp.eq_3band ?? {}), mid_db: v }, eq_enabled: true }, true)
                      }
                    />
                    <AppleSlider
                      compact
                      bipolar
                      label="Agudos"
                      min={-6}
                      max={6}
                      step={0.5}
                      defaultValue={0}
                      accentColor={trackAccent}
                      disabled={!eqEnabled || masterBypass}
                      value={dsp.eq_3band?.high_db ?? 0}
                      formatValue={(v) => `${v > 0 ? "+" : ""}${v.toFixed(1)} dB`}
                      onChange={(v) =>
                        mutateTrackDsp({ eq_3band: { ...(dsp.eq_3band ?? {}), high_db: v }, eq_enabled: true }, false)
                      }
                      onCommit={(v) =>
                        mutateTrackDsp({ eq_3band: { ...(dsp.eq_3band ?? {}), high_db: v }, eq_enabled: true }, true)
                      }
                    />
                  </div>

                  <div style={{ display: "flex", flexDirection: "column", gap: 6, marginTop: 4 }}>
                    <AppleSwitch
                      compact
                      label="De-Clicker (Estalos impulsivos)"
                      checked={Boolean(dsp.de_clicker_enabled)}
                      disabled={masterBypass}
                      accentColor={trackAccent}
                      onChange={(v) => mutateTrackDsp({ de_clicker_enabled: v }, true)}
                    />
                    <AppleSwitch
                      compact
                      label="Expansor Anti-Ruído de Fundo"
                      checked={Boolean(dsp.downward_expander_enabled)}
                      disabled={masterBypass}
                      accentColor={trackAccent}
                      onChange={(v) => mutateTrackDsp({ downward_expander_enabled: v }, true)}
                    />
                  </div>
                </div>
              </div>

              {/* Plugin 2: Simulador de Janela / Vidro */}
              <div className={`plugin-card ${!occlusionEnabled || masterBypass ? "bypassed" : ""}`}>
                <div className="plugin-card-head">
                  <div style={{ display: "flex", alignItems: "center", gap: 7 }}>
                    <span className={`plugin-led ${occlusionEnabled && !masterBypass ? "on" : ""}`} />
                    <strong style={{ fontSize: 12 }}>Simulador de Janela / Vidro</strong>
                  </div>
                  <AppleSwitch
                    compact
                    ariaLabel="Ativar Simulador de Janela"
                    checked={occlusionEnabled}
                    accentColor={trackAccent}
                    disabled={masterBypass}
                    onChange={(v) =>
                      mutateTrackDsp(
                        {
                          occlusion_enabled: v,
                          window_occlusion_pct: v && (dsp.window_occlusion_pct ?? 0) < 1 ? 40 : dsp.window_occlusion_pct,
                        },
                        true
                      )
                    }
                  />
                </div>
                <div className="plugin-card-body">
                  <AppleSlider
                    label="Oclusão Acústica"
                    min={0}
                    max={100}
                    step={1}
                    defaultValue={0}
                    accentColor={trackAccent}
                    disabled={!occlusionEnabled || masterBypass}
                    value={Math.round(dsp.window_occlusion_pct ?? 0)}
                    formatValue={(v) => `${Math.round(v)}%`}
                    onChange={(v) => mutateTrackDsp({ window_occlusion_pct: v }, false)}
                    onCommit={(v) => mutateTrackDsp({ window_occlusion_pct: v }, true)}
                  />
                </div>
              </div>

              {/* Plugin 3: Reverb Espacial Stereo (inclui Pre-Delay!) */}
              <div className={`plugin-card ${!reverbEnabled || masterBypass ? "bypassed" : ""}`}>
                <div className="plugin-card-head">
                  <div style={{ display: "flex", alignItems: "center", gap: 7 }}>
                    <span className={`plugin-led ${reverbEnabled && !masterBypass ? "on" : ""}`} />
                    <strong style={{ fontSize: 12 }}>Reverb Espacial Stereo</strong>
                  </div>
                  <AppleSwitch
                    compact
                    ariaLabel="Ativar Reverb Espacial"
                    checked={reverbEnabled}
                    accentColor={trackAccent}
                    disabled={masterBypass}
                    onChange={(v) =>
                      mutateTrackDsp(
                        {
                          reverb_enabled: v,
                          reverb_mix: v && (dsp.reverb_mix ?? 0) < 0.01 ? 0.16 : dsp.reverb_mix,
                        },
                        true
                      )
                    }
                  />
                </div>
                <div className="plugin-card-body">
                  <label style={{ display: "flex", alignItems: "center", justifyContent: "space-between", gap: 8, fontSize: 12 }}>
                    Espaço
                    <select
                      disabled={!reverbEnabled || masterBypass}
                      value={dsp.ir_preset ?? ""}
                      onChange={(event) => mutateTrackDsp({ ir_preset: event.target.value || undefined }, true)}
                    >
                      <option value="">Natural (ajustável)</option>
                      {dsp.ir_preset && !spaces.some(([id]) => id === dsp.ir_preset) && (
                        <option value={dsp.ir_preset}>{dsp.ir_preset}</option>
                      )}
                      {spaces.map(([id, name]) => <option key={id} value={id}>{name}</option>)}
                    </select>
                  </label>
                  <AppleSlider
                    label="Mix Wet"
                    min={0}
                    max={100}
                    step={1}
                    defaultValue={16}
                    accentColor={trackAccent}
                    disabled={!reverbEnabled || masterBypass}
                    value={Math.round((dsp.reverb_mix ?? 0) * 100)}
                    formatValue={(v) => `${Math.round(v)}%`}
                    onChange={(v) => mutateTrackDsp({ reverb_mix: v / 100 }, false)}
                    onCommit={(v) => mutateTrackDsp({ reverb_mix: v / 100 }, true)}
                  />
                  <AppleSlider
                    label="Pre-Delay"
                    min={0}
                    max={60}
                    step={1}
                    defaultValue={18}
                    accentColor={trackAccent}
                    disabled={!reverbEnabled || masterBypass}
                    value={Math.round(dsp.reverb_pre_delay_ms ?? 18)}
                    formatValue={(v) => `${Math.round(v)} ms`}
                    onChange={(v) => mutateTrackDsp({ reverb_pre_delay_ms: v, reverb_enabled: true }, false)}
                    onCommit={(v) => mutateTrackDsp({ reverb_pre_delay_ms: v, reverb_enabled: true }, true)}
                  />
                  <AppleSlider
                    label="Tamanho da Sala"
                    min={0}
                    max={100}
                    step={1}
                    defaultValue={50}
                    accentColor={trackAccent}
                    disabled={!reverbEnabled || masterBypass || Boolean(dsp.ir_preset)}
                    value={Math.round((dsp.reverb_room_size ?? 0.5) * 100)}
                    formatValue={(v) => `${Math.round(v)}%`}
                    onChange={(v) => mutateTrackDsp({ reverb_room_size: v / 100 }, false)}
                    onCommit={(v) => mutateTrackDsp({ reverb_room_size: v / 100 }, true)}
                  />
                  <AppleSlider
                    label="Amortecimento (Damping)"
                    min={0}
                    max={100}
                    step={1}
                    defaultValue={50}
                    accentColor={trackAccent}
                    disabled={!reverbEnabled || masterBypass || Boolean(dsp.ir_preset)}
                    value={Math.round((dsp.reverb_damping ?? 0.5) * 100)}
                    formatValue={(v) => `${Math.round(v)}%`}
                    onChange={(v) => mutateTrackDsp({ reverb_damping: v / 100 }, false)}
                    onCommit={(v) => mutateTrackDsp({ reverb_damping: v / 100 }, true)}
                  />
                </div>
              </div>

              {/* Plugin 4: Imagem Estéreo Mid-Side */}
              <div className={`plugin-card ${!stereoEnabled || masterBypass ? "bypassed" : ""}`}>
                <div className="plugin-card-head">
                  <div style={{ display: "flex", alignItems: "center", gap: 7 }}>
                    <span className={`plugin-led ${stereoEnabled && !masterBypass ? "on" : ""}`} />
                    <strong style={{ fontSize: 12 }}>Imagem Estéreo Mid-Side</strong>
                  </div>
                  <AppleSwitch
                    compact
                    ariaLabel="Ativar Imagem Estéreo"
                    checked={stereoEnabled}
                    accentColor={trackAccent}
                    disabled={masterBypass}
                    onChange={(v) => mutateTrackDsp({ stereo_enabled: v }, true)}
                  />
                </div>
                <div className="plugin-card-body">
                  <AppleSlider
                    label="Abertura Estéreo"
                    min={0}
                    max={200}
                    step={5}
                    defaultValue={100}
                    accentColor={trackAccent}
                    disabled={!stereoEnabled || masterBypass}
                    value={Math.round((dsp.stereo_width ?? 1.0) * 100)}
                    formatValue={(v) => `${Math.round(v)}%`}
                    onChange={(v) => mutateTrackDsp({ stereo_width: v / 100, stereo_enabled: true }, false)}
                    onCommit={(v) => mutateTrackDsp({ stereo_width: v / 100, stereo_enabled: true }, true)}
                  />
                </div>
              </div>

              {/* Plugin 5: Calor Analógico (Tape Warmth 2x Oversampled) */}
              <div className={`plugin-card ${!warmthEnabled || masterBypass ? "bypassed" : ""}`}>
                <div className="plugin-card-head">
                  <div style={{ display: "flex", alignItems: "center", gap: 7 }}>
                    <span className={`plugin-led ${warmthEnabled && !masterBypass ? "on" : ""}`} />
                    <strong style={{ fontSize: 12 }}>Calor Analógico (Tape Warmth)</strong>
                  </div>
                  <AppleSwitch
                    compact
                    ariaLabel="Ativar Calor Analógico"
                    checked={warmthEnabled}
                    accentColor={trackAccent}
                    disabled={masterBypass}
                    onChange={(v) =>
                      mutateTrackDsp(
                        {
                          warmth_enabled: v,
                          tape_warmth_pct: v && (dsp.tape_warmth_pct ?? 0) < 1 ? 25 : dsp.tape_warmth_pct,
                        },
                        true
                      )
                    }
                  />
                </div>
                <div className="plugin-card-body">
                  <AppleSlider
                    label="Saturação Aveludada"
                    min={0}
                    max={100}
                    step={1}
                    defaultValue={0}
                    accentColor={trackAccent}
                    disabled={!warmthEnabled || masterBypass}
                    value={Math.round(dsp.tape_warmth_pct ?? 0)}
                    formatValue={(v) => `${Math.round(v)}%`}
                    onChange={(v) => mutateTrackDsp({ tape_warmth_pct: v }, false)}
                    onCommit={(v) => mutateTrackDsp({ tape_warmth_pct: v }, true)}
                  />
                </div>
              </div>

              {/* Plugin 6: Auto-Pan Orgânico */}
              <div className={`plugin-card ${!autopanEnabled || masterBypass ? "bypassed" : ""}`}>
                <div className="plugin-card-head">
                  <div style={{ display: "flex", alignItems: "center", gap: 7 }}>
                    <span className={`plugin-led ${autopanEnabled && !masterBypass ? "on" : ""}`} />
                    <strong style={{ fontSize: 12 }}>Auto-Pan Orgânico (Vento)</strong>
                  </div>
                  <AppleSwitch
                    compact
                    ariaLabel="Ativar Auto-Pan"
                    checked={autopanEnabled}
                    accentColor={trackAccent}
                    disabled={masterBypass}
                    onChange={(v) =>
                      mutateTrackDsp(
                        {
                          autopan_enabled: v,
                          wind_autopan_depth: v && (dsp.wind_autopan_depth ?? 0) < 0.01 ? 0.5 : dsp.wind_autopan_depth,
                          wind_autopan_hz: (dsp.wind_autopan_hz ?? 0) <= 0 ? 0.08 : dsp.wind_autopan_hz,
                        },
                        true
                      )
                    }
                  />
                </div>
                <div className="plugin-card-body">
                  <AppleSlider
                    label="Profundidade LFO"
                    min={0}
                    max={100}
                    step={1}
                    defaultValue={0}
                    accentColor={trackAccent}
                    disabled={!autopanEnabled || masterBypass}
                    value={Math.round((dsp.wind_autopan_depth ?? 0) * 100)}
                    formatValue={(v) => `${Math.round(v)}%`}
                    onChange={(v) =>
                      mutateTrackDsp(
                        {
                          wind_autopan_depth: v / 100,
                          wind_autopan_hz: (dsp.wind_autopan_hz ?? 0) <= 0 ? 0.08 : dsp.wind_autopan_hz,
                        },
                        false
                      )
                    }
                    onCommit={(v) =>
                      mutateTrackDsp(
                        {
                          wind_autopan_depth: v / 100,
                          wind_autopan_hz: (dsp.wind_autopan_hz ?? 0) <= 0 ? 0.08 : dsp.wind_autopan_hz,
                        },
                        true
                      )
                    }
                  />
                  <AppleSlider
                    label="Frequência LFO"
                    min={0.02}
                    max={0.5}
                    step={0.01}
                    defaultValue={0.08}
                    accentColor={trackAccent}
                    disabled={!autopanEnabled || masterBypass}
                    value={dsp.wind_autopan_hz ?? 0.08}
                    formatValue={(v) => `${v.toFixed(2)} Hz`}
                    onChange={(v) => mutateTrackDsp({ wind_autopan_hz: v }, false)}
                    onCommit={(v) => mutateTrackDsp({ wind_autopan_hz: v }, true)}
                  />
                </div>
              </div>

              {/* Remix Sem Costura */}
              {selSeg && selSeg.remix_mode !== "OneShot_Event" && (
                <div className="plugin-card">
                  <div className="plugin-card-head">
                    <strong style={{ fontSize: 12 }}>Remix Sem Costura ({selSeg.segment_id})</strong>
                  </div>
                  <div className="plugin-card-body">
                    <AppleSlider
                      label="Crossfade"
                      min={80}
                      max={3500}
                      step={20}
                      defaultValue={1800}
                      accentColor={trackAccent}
                      value={selSeg.crossfade_ms}
                      formatValue={(v) => `${Math.round(v)} ms`}
                      onChange={(v) =>
                        mutateEdl((d) => {
                          const t = d.tracks.find((x) => x.id === selTrack.id);
                          const s = t?.segments.find((x) => x.segment_id === selSeg.segment_id);
                          if (s) s.crossfade_ms = v;
                          return d;
                        }, false)
                      }
                      onCommit={(v) =>
                        mutateEdl((d) => {
                          const t = d.tracks.find((x) => x.id === selTrack.id);
                          const s = t?.segments.find((x) => x.segment_id === selSeg.segment_id);
                          if (s) s.crossfade_ms = v;
                          return d;
                        }, true)
                      }
                    />

                    <AppleSlider
                      label="Variedade de Fatiamento"
                      min={0}
                      max={100}
                      step={5}
                      defaultValue={65}
                      accentColor={trackAccent}
                      value={selSeg.slack_variation_pct ?? 65}
                      formatValue={(v) => `${Math.round(v)}%`}
                      onChange={(v) =>
                        mutateEdl((d) => {
                          const t = d.tracks.find((x) => x.id === selTrack.id);
                          const s = t?.segments.find((x) => x.segment_id === selSeg.segment_id);
                          if (s) s.slack_variation_pct = v;
                          return d;
                        }, false)
                      }
                      onCommit={(v) =>
                        mutateEdl((d) => {
                          const t = d.tracks.find((x) => x.id === selTrack.id);
                          const s = t?.segments.find((x) => x.segment_id === selSeg.segment_id);
                          if (s) s.slack_variation_pct = v;
                          return d;
                        }, true)
                      }
                    />

                    <button
                      type="button"
                      className="btn btn-primary"
                      style={{ marginTop: 4, width: "100%", justifyContent: "center" }}
                      onClick={() =>
                        mutateEdl((d) => {
                          const t = d.tracks.find((x) => x.id === selTrack.id);
                          const s = t?.segments.find((x) => x.segment_id === selSeg.segment_id);
                          if (s) s.segment_seed = Math.floor(Math.random() * 9_000_000) + 1;
                          return d;
                        }, true)
                      }
                    >
                      Refatiar este bloco
                    </button>
                  </div>
                </div>
              )}
            </>
          )}
        </div>
      )}

      {dockTab === "report" && (
        <div className="dock-body" style={{ userSelect: "text" }}>
          {!report && (
            <div style={{ color: "var(--text-muted)", fontSize: 12 }}>
              O relatório aparece quando o Auditor de QA terminar
            </div>
          )}


          {report?.originality && <section className="audit-panel">
            <strong>Originalidade · {verdictLabel(report.originality)}</strong>
            <div className="audit-values">
              <div data-fail={report.originality.max_source_reuse_pct > 25 || (report.originality.same_channel_max_reuse_pct ?? 0) > 18}>Maior vídeo<b>{pct1(report.originality.max_source_reuse_pct)}</b>Até 25,0% · neste canal {pct1(report.originality.same_channel_max_reuse_pct)} de 18,0%</div>
              <div data-fail={(report.originality.same_channel_cumulative_reuse_pct ?? 0) > (report.originality.cumulative_limit_pct ?? Infinity)}>Acumulado no canal<b>{pct1(report.originality.same_channel_cumulative_reuse_pct)}</b>{report.originality.cumulative_limit_pct ? "Até " + pct1(report.originality.cumulative_limit_pct) : "Só avisa"}</div>
              <div>Acumulado geral<b>{pct1(report.originality.global_cumulative_reuse_pct)}</b>Todos os canais</div>
              <div>Dentro deste vídeo<b>{pct1(report.originality.internal_reuse_pct)}</b>Volta a gravações já usadas</div>
              {report.originality.base_distinct_pct != null && <div data-fail={!!report.originality.base_missing?.length}>Chuva principal<b>{pct1(report.originality.base_distinct_pct)}</b>De material diferente · {plural(report.originality.base_recordings ?? 0, "gravação", "gravações")}</div>}
              <div data-fail={(report.originality.creative_similarity ?? 0) > .35}>Semelhança<b>{report.originality.creative_similarity?.toFixed(4) ?? "—"}</b>Até 0,35</div>
            </div>
            {report.originality.closest_video ? "Maior reuso com " + report.originality.closest_video : "Sem trechos em comum no histórico"}
            {!!report.originality.channel_cooldown_violations?.length && <div>Já tocaram nos últimos 5 vídeos do canal · {report.originality.channel_cooldown_violations.join(", ")}</div>}
            {!!report.originality.internal_repeats?.length && <div>Mais repetidas neste vídeo · {report.originality.internal_repeats.slice(0, 5).map(([name, count]) => `${name} (${count}×)`).join(", ")}</div>}
            {!!report.originality.base_missing?.length && <div>Faltam no acervo · {report.originality.base_missing.map(([name, count]) => `${plural(count, "gravação", "gravações")} de ${name}`).join(", ")}</div>}
            <div>Distância criativa mínima · {report.originality.creative_similarity ? report.originality.creative_distance.toFixed(4) : "sem referência"}</div>
            {report.export_measurement?.acoustic_match && <div>Similaridade acústica final: {pct1(report.export_measurement.acoustic_match[0])} (vs {report.export_measurement.acoustic_match[1]})</div>}
          </section>}
          {report?.export_measurement && <section className="audit-panel">
            <strong>Exportação integral</strong>
            {(report.export_measurement.readings?.length ? report.export_measurement.readings : [{...report.export_measurement,format:"Mix"}]).map(r=><div key={r.format}>{r.format.toUpperCase()} · {r.integrated_lufs.toFixed(2)} LUFS · {r.true_peak_dbtp.toFixed(2)} dBTP</div>)}
            {new Date(report.export_measurement.measured_at).toLocaleString("pt-BR")}
          </section>}
          {report && !report.qa_badge && <div className="audit-panel">QA pendente para esta edição. Exporte para medir o áudio.</div>}
          {!!report?.audition_bookmarks?.length && <section className="audit-panel">
            <strong>Pontos para ouvir</strong>
            {report.audition_bookmarks.map((m,i)=><button key={i} onClick={()=>onJumpAndPlay(m.time_sec)}>▶ {new Date(m.time_sec*1000).toISOString().slice(11,19)} · {m.label}</button>)}
          </section>}
          {report?.narrative_check && (
            <div className="chat-card">
              <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center", marginBottom: 6 }}>
                <strong style={{ fontSize: 12, fontWeight: 500 }}>Fidelidade à narrativa</strong>
                <span className="agent-tag" title="camadas no lugar pedido · com o som pedido">
                  {report.narrative_check.layers_placed ?? report.narrative_check.layers_ok}/{report.narrative_check.layers_total} no lugar ·{" "}
                  {report.narrative_check.layers_ok} com o som pedido
                </span>
              </div>
              <ul className="notes-list">
                {report.narrative_check.items.map((item, i) => (
                  <li key={i} title={item.detail}>
                    <span style={{ color: item.status === "ok" ? "var(--text-secondary)" : "var(--warning, #d9a441)" }}>
                      {item.status === "ok" ? "✓" : item.status === "ausente" ? "✗" : "~"}
                    </span>{" "}
                    <strong style={{ fontWeight: 500 }}>{item.som}</strong> — {item.detail}
                  </li>
                ))}
              </ul>
              {!!report.narrative_check.missing_in_library.length && (
                <div style={{ fontSize: 11.5, color: "var(--text-secondary)", marginTop: 6 }}>
                  Faltam no acervo (vale gravar ou baixar): {report.narrative_check.missing_in_library.join(", ")}.
                </div>
              )}
            </div>
          )}

          {!!report?.creative_notes?.length && (
            <div className="chat-card">
              <strong style={{ fontSize: 12, fontWeight: 500 }}>Decisões deste vídeo</strong>
              <ul className="notes-list" style={{ marginTop: 8 }}>
                {report.creative_notes.map((n, i) => (
                  <li key={i}>{n}</li>
                ))}
              </ul>
            </div>
          )}

          {report?.qa_badge && (
            <div className="chat-card">
              <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center", marginBottom: 6 }}>
                <strong style={{ fontSize: 12, fontWeight: 500 }}>QA de áudio</strong>
                <span className="agent-tag">{report.qa_badge.approved ? "aprovado" : "revisar"}</span>
              </div>
              <div className="mono" style={{ fontSize: 11, color: "var(--text-secondary)", display: "grid", gridTemplateColumns: "1fr 1fr", gap: 4 }}>
                <span title={report.export_measurement?undefined:"Trecho curto do vídeo. O volume do vídeo inteiro é medido na exportação."}>{report.export_measurement?"LUFS":"LUFS em 6 s"}: {report.qa_badge.integrated_lufs.toFixed(1)}</span>
                <span>True Peak: {report.qa_badge.true_peak_dbtp.toFixed(1)} dBTP</span>
                <span>Fase L/R: {report.qa_badge.phase_correlation.toFixed(2)}</span>
                <span>Piso: {report.qa_badge.noise_floor_dbfs.toFixed(1)} dBFS</span>
                <span>Chiado: {report.qa_badge.hiss_ratio_db.toFixed(2)} dB</span>
                <span>Salto: {report.qa_badge.seam_max_delta_db.toFixed(2)} dB</span>
                {report.qa_badge.failed_join_sec!=null && <span>Revisar emenda em {new Date(report.qa_badge.failed_join_sec*1000).toISOString().slice(11,19)} · acima de 1,5 dB</span>}
                <span style={{gridColumn:"1/-1"}}>Pico ≤ {((project?.edl?.true_peak_max_dbtp ?? -1)+0.15).toFixed(2)} dBTP · fase ≥ 0,10 · chiado 8–16 kHz &lt; 4,5 dB</span>
              </div>
            </div>
          )}

          {project?.info.scene_plan && (
            <div className="chat-card">
              <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center", marginBottom: 6 }}>
                <strong style={{ fontSize: 12, fontWeight: 500 }}>Plano de cena</strong>
                <span className="badge" style={{ fontSize: 10 }}>
                  {project.info.scene_plan.environment_mode === "outdoor"
                    ? "Ambiente Aberto"
                    : project.info.scene_plan.environment_mode === "indoor"
                    ? "Ambiente Fechado"
                    : "Abrigado"}
                </span>
              </div>
              <div style={{ fontSize: 11.5, color: "var(--text-secondary)", lineHeight: 1.45 }}>
                {project.info.scene_plan.acoustic_summary}
              </div>
            </div>
          )}

          {report && (
            <div className="chat-card" style={{ whiteSpace: "pre-wrap", fontSize: 12, color: "var(--text-secondary)", lineHeight: 1.48 }}>
              {report.summary_md}
            </div>
          )}

          {report?.layers_breakdown.map((lb) => (
            <div key={lb.track_id} className="chat-card">
              <div style={{ fontWeight: 600, fontSize: 12, marginBottom: 2 }}>{lb.track_name}</div>
              <div className="mono" style={{ fontSize: 11, color: "var(--text-muted)", marginBottom: 6 }}>
                {lb.filename}
              </div>
              <div style={{ display: "flex", flexDirection: "column", gap: 4 }}>
                {lb.slices.map((sl, idx) => (
                  <div
                    key={idx}
                    style={{
                      display: "flex",
                      justifyContent: "space-between",
                      alignItems: "center",
                      fontSize: 11,
                      color: "var(--text-secondary)",
                    }}
                  >
                    <span className="mono">
                      [{sl.source}] → {sl.timeline}
                    </span>
                    <button
                      type="button"
                      className="btn"
                      style={{ padding: "2px 7px", fontSize: 10.5 }}
                      onClick={() => onJumpAndPlay(sl.jump_to_sec)}
                    >
                      <Icon name="play" size={12} /> Ouvir
                    </button>
                  </div>
                ))}
              </div>
              <div style={{ fontSize: 11, color: "var(--text-muted)", marginTop: 6 }}>{lb.notes}</div>
            </div>
          ))}
        </div>
      )}
    </aside>
  );
}
