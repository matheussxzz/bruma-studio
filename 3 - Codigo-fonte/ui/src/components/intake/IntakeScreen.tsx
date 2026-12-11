import { StudioRecents } from "./StudioLibrary";
import { StudioAiStatus } from "./StudioAiStatus";
import { SENSATIONS } from "./sensations";
import { version } from "../../../package.json";

import { useEffect, useRef, useState } from "react";
import { open } from "@tauri-apps/plugin-dialog";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { api, isTauri } from "../../ipc/api";
import type { IntensityLevel, SensationId, SoundDescription } from "../../ipc/types";
import { useStudio } from "../../stores/studioStore";
import { AppleSegmented } from "../apple/AppleSegmented";
import { Icon } from "../apple/Icon";

const DURATIONS = [
  { label: "1h", value: 3600 },
  { label: "3h", value: 10800 },
  { label: "8h", value: 28800 },
  { label: "10h", value: 36000 },
  { label: "12h", value: 43200 },
];

const INTENSITIES: { value: IntensityLevel; label: string }[] = [
  { value: "suave", label: "Suave" },
  { value: "equilibrada", label: "Equilibrada" },
  { value: "intensa", label: "Intensa" },
];

const INSPIRATION_CHIPS = [
  {
    label: "Floresta ao ar livre",
    title: "Chuva Forte na Floresta ao Ar Livre (10 Horas)",
    description:
      "Chuva contínua ao ar livre caindo nas folhas da floresta, brisa natural nas árvores, sem janela, sem abafar e sem trovões.",
    sensation: "relaxar" as SensationId,
  },
  {
    label: "Janela com lareira",
    title: "Chuva na Janela com Lareira Aconchegante (10 Horas para Dormir)",
    description:
      "Chuva suave batendo no vidro da janela à noite, lareira estalando lá dentro, vento leve ao fundo e trovões bem distantes.",
    sensation: "dormir_profundo" as SensationId,
  },
  {
    label: "Barraca na mata",
    title: "Chuva na Barraca no Meio da Floresta (10 Horas)",
    description:
      "Gotas constantes na lona da barraca em clareira na mata, riacho suave próximo e grilos discretos, sem trovões.",
    sensation: "acalmar" as SensationId,
  },
  {
    label: "Tempestade com vento",
    title: "Tempestade Noturna Intensa com Trovões e Ventania (10 Horas)",
    description:
      "Tempestade forte ao ar livre com chuva densa, rajadas de vento nas copas e trovoadas profundas em atos crescentes.",
    sensation: "tempestade" as SensationId,
  },
];

function fmtDur(sec: number): string {
  const h = Math.floor(sec / 3600);
  const m = Math.floor((sec % 3600) / 60);
  return h > 0 ? `${h}h${m.toString().padStart(2, "0")}` : `${m} min`;
}

function envModeLabel(mode: "outdoor" | "indoor" | "sheltered", occPct: number) {
  if (mode === "outdoor") return "Ao ar livre · sem oclusão";
  if (mode === "indoor") return `Dentro de casa · vidro ${Math.round(occPct)}%`;
  return `Abrigado · cobertura ${Math.round(occPct)}%`;
}

function modelLabel(id: string | null | undefined, list: { id: string; label: string }[] | undefined) {
  if (!id) return "";
  return list?.find((m) => m.id === id)?.label ?? id;
}

export function IntakeScreen({ active, onOpenRain }: { active: boolean; onOpenRain: (id?: string) => void }) {
  const {
    settings,
    categories,


    aiModels,

    scanning,
    scanProgress,
    scenePlan,
    analyzeSceneBrief,
    refreshVault,
    setVaultRoots,


    openProjectBySlug,
    createAndCompose,
  } = useStudio();

  const [title, setTitle] = useState(
    "Som de Chuva na Janela com Vista para a Floresta (10 Horas para Dormir)"
  );
  const [description, setDescription] = useState(
    "Chuva batendo suavemente no vidro da janela à noite com vista para a floresta, vento leve nas copas e trovões bem distantes para dormir profundo."
  );
  const [imagePath, setImagePath] = useState<string | null>(null);
  const [durationSec, setDurationSec] = useState(36000);
  const [sensation, setSensation] = useState<SensationId>("dormir_profundo");
  const [intensity, setIntensity] = useState<IntensityLevel>("equilibrada");
  const [dragging, setDragging] = useState(false);
  const [busyStart, setBusyStart] = useState(false);
  const [analysisError, setAnalysisError] = useState<string | null>(null);
  const [describing, setDescribing] = useState(false);
  const [descInfo, setDescInfo] = useState<SoundDescription | null>(null);
  const [extraNotes, setExtraNotes] = useState("");

  const fileInputRef = useRef<HTMLInputElement | null>(null);
  const analyzeReqRef = useRef(0);
  const describeReqRef = useRef(0);
  // v5: o título gerado só substitui o atual se você ainda não digitou o seu.
  const titleEditedRef = useRef(false);
  const [imgSrc, setImgSrc] = useState<string | null>(null);
  const [imgError, setImgError] = useState<string | null>(null);
  const userPickedSensationRef = useRef(false);


  // v5: a prévia vem do app como data URL, então aparece de qualquer pasta (Desktop, Downloads, D:...).
  useEffect(() => {
    let alive = true;
    setImgError(null);
    if (!imagePath) {
      setImgSrc(null);
      return;
    }
    api
      .loadImagePreview(imagePath)
      .then((src) => alive && setImgSrc(src))
      .catch((e) => {
        if (!alive) return;
        setImgSrc(null);
        setImgError(String(e));
      });
    return () => {
      alive = false;
    };
  }, [imagePath]);

  useEffect(() => {
    if (!active || !isTauri()) return;
    let unlisten: (() => void) | undefined;
    let disposed = false;
    getCurrentWebview()
      .onDragDropEvent((ev) => {
        if (ev.payload.type === "over") setDragging(true);
        else if (ev.payload.type === "leave") setDragging(false);
        else if (ev.payload.type === "drop") {
          setDragging(false);
          const first = ev.payload.paths?.[0];
          if (first && /\.(png|jpe?g|webp|bmp)$/i.test(first)) {
            setImagePath(first);
          }
        }
      })
      .then((fn) => {
        if (disposed) fn();
        else unlisten = fn;
      })
      .catch(() => {});
    return () => {
      disposed = true;
      unlisten?.();
      setDragging(false);
    };
  }, [active]);

  // Plano de cena ao vivo (título + descrição + imagem + sensação + intensidade)
  useEffect(() => {
    const reqId = ++analyzeReqRef.current;
    if (!active) return;
    setAnalysisError(null);
    const timer = window.setTimeout(async () => {
      try {
        const res = await analyzeSceneBrief({
          imagePath,
          title,
          description,
          sensation: userPickedSensationRef.current ? sensation : null,
          intensity,
        });
        if (analyzeReqRef.current !== reqId || !res) return;
        if (!userPickedSensationRef.current && res.suggested_sensation) {
          setSensation(res.suggested_sensation);
        }
      } catch (err) {
        if (analyzeReqRef.current !== reqId) return;
        setAnalysisError(String(err));
      }
    }, 240);
    return () => window.clearTimeout(timer);
  }, [active, imagePath, title, description, sensation, intensity, analyzeSceneBrief]);

  // v4: ao receber uma imagem, o Descritor escreve a descrição sonora (editável).
  const describeFromImage = async (path: string | null = imagePath, notes = extraNotes) => {
    if (!path) return;
    const reqId = ++describeReqRef.current;
    setDescribing(true);
    try {
      const res = await api.describeImageSound({ imagePath: path, title, notes });
      if (describeReqRef.current !== reqId) return;
      setDescription(res.text);
      if (res.title && !titleEditedRef.current) setTitle(res.title);
      setDescInfo(res);
    } catch (err) {
      if (describeReqRef.current !== reqId) return;
      setDescInfo({ text: "", source: "local", warning: String(err) });
    } finally {
      if (describeReqRef.current === reqId) setDescribing(false);
    }
  };

  const acceptImage = (path: string) => {
    setImagePath(path);
    void describeFromImage(path);
  };

  const pickImage = async () => {
    if (isTauri()) {
      const file = await open({
        multiple: false,
        filters: [{ name: "Imagens", extensions: ["png", "jpg", "jpeg", "webp"] }],
      });
      if (typeof file === "string") acceptImage(file);
      return;
    }
    fileInputRef.current?.click();
  };

  const handleBrowserFile = (file: File | undefined) => {
    if (!file) return;
    acceptImage(URL.createObjectURL(file));
  };

  const pickVaultDir = async () => {
    if (!isTauri()) return;
    const dir = await open({ directory: true, multiple: false });
    if (typeof dir === "string") {
      await setVaultRoots([dir]);
    }
  };

  const handleStart = async () => {
    if (!title.trim() || busyStart) return;
    setBusyStart(true);
    try {
      const fullDescription = extraNotes.trim()
        ? `${description.trim()}\n\nPedidos extras: ${extraNotes.trim()}`
        : description;
      await createAndCompose({
        title,
        description: fullDescription,
        sensation,
        intensity,
        imagePath,
        durationSec,
        stylePreset: sensation,
      });
    } finally {
      setBusyStart(false);
    }
  };

  const applyInspiration = (chip: (typeof INSPIRATION_CHIPS)[number]) => {
    setTitle(chip.title);
    titleEditedRef.current = false;
    setDescription(chip.description);
    setDescInfo(null);
    userPickedSensationRef.current = true;
    setSensation(chip.sensation);
  };

  const totalClips = categories.reduce((s, c) => s + c.count, 0);
  const activeSensMeta = SENSATIONS.find((s) => s.id === sensation) ?? SENSATIONS[0];
  return (
    <div className="intake-shell" hidden={!active}>
      <header className="topbar">
        <div className="brand">
          <img className="brand-icon" src="/bruma.png" alt="" />
          <span className="brand-name">Bruma Studio</span>
          <span className="brand-version mono">{version.replace(/\.0$/, "")}</span>
        </div>

        <div className="topbar-actions">
          <button className="btn" type="button" onClick={() => onOpenRain()}>Estúdio de chuva</button>
          <StudioAiStatus />
        </div>
      </header>


      <main className="intake-main">
        <section className="intake-card">
          <div className="intake-col">
            <div className="field">
              <div className="field-head">
                <span className="field-label">Imagem do vídeo</span>
                <span className="field-hint">Opcional</span>
              </div>
              {!isTauri() && (
                <input
                  ref={fileInputRef}
                  type="file"
                  accept="image/png,image/jpeg,image/webp,image/bmp"
                  style={{ display: "none" }}
                  onChange={(e) => handleBrowserFile(e.target.files?.[0])}
                />
              )}
              <div
                className={`dropzone ${dragging ? "drag" : ""} ${imgSrc ? "has-image" : ""}`}
                onClick={pickImage}
                onDragOver={(e) => {
                  if (!isTauri()) {
                    e.preventDefault();
                    setDragging(true);
                  }
                }}
                onDragLeave={() => {
                  if (!isTauri()) setDragging(false);
                }}
                onDrop={(e) => {
                  if (!isTauri()) {
                    e.preventDefault();
                    setDragging(false);
                    const file = e.dataTransfer.files?.[0];
                    if (file && file.type.startsWith("image/")) handleBrowserFile(file);
                  }
                }}
              >
                {imgSrc ? (
                  <>
                    <img src={imgSrc} alt="Imagem do vídeo" />
                    <button
                      type="button"
                      className="btn btn-overlay"
                      onClick={(e) => {
                        e.stopPropagation();
                        setImagePath(null);
                        setDescInfo(null);
                      }}
                    >
                      <Icon name="x" size={14} /> Remover
                    </button>
                  </>
                ) : (
                  <div className="dropzone-empty">
                    <Icon name="image" size={18} />
                    <div>
                      <div className="dropzone-title">
                        {imgError ? "Não consegui abrir esta imagem" : "Arraste a imagem ou clique para escolher"}
                      </div>
                      <div className="dropzone-sub">
                        {imgError ?? "O Descritor escreve o título e a descrição sonora a partir dela"}
                      </div>
                    </div>
                  </div>
                )}
              </div>
            </div>

            <div className="field">
              <label className="field-label" htmlFor="video-title-input">
                Título
              </label>
              <input
                id="video-title-input"
                className="input"
                value={title}
                onChange={(e) => {
                  titleEditedRef.current = true;
                  setTitle(e.target.value);
                }}
                placeholder="Chuva forte na floresta ao ar livre (10 horas)"
              />
            </div>

            <div className="field">
              <div className="field-head">
                <label className="field-label" htmlFor="sound-description-input">
                  Descrição sonora
                </label>
                <div className="field-head-actions">
                  {imagePath && (
                    <button type="button" className="btn btn-quiet" disabled={describing} onClick={() => describeFromImage()}>
                      <Icon name="wand" size={14} />
                      {describing ? "Escrevendo…" : "Reescrever pela imagem"}
                    </button>
                  )}
                </div>
              </div>
              <textarea
                id="sound-description-input"
                className={`input textarea-brief ${describing ? "is-busy" : ""}`}
                rows={6}
                value={description}
                onChange={(e) => setDescription(e.target.value)}
                placeholder="Onde o ouvinte está, onde a chuva cai, o que incluir e o que evitar (sem trovões, sem abafar)"
              />
              {descInfo && !describing && (
                <div className="field-caption">
                  {descInfo.source === "claude"
                    ? `Escrita por ${modelLabel(descInfo.model, aiModels?.models)} a partir da imagem. Edite à vontade antes de compor`
                    : "Gerada pela análise local da imagem. Edite à vontade antes de compor"}
                </div>
              )}
              {descInfo?.warning && <div className="field-warning">{descInfo.warning}</div>}
              <div className="chips">
                {INSPIRATION_CHIPS.map((chip) => (
                  <button key={chip.label} type="button" className="chip" onClick={() => applyInspiration(chip)}>
                    {chip.label}
                  </button>
                ))}
              </div>
            </div>

            <div className="field">
              <label className="field-label" htmlFor="extra-notes-input">
                Quer acrescentar algo
              </label>
              <input
                id="extra-notes-input"
                className="input"
                value={extraNotes}
                onChange={(e) => setExtraNotes(e.target.value)}
                placeholder="Ex.: incluir lareira e riacho, sem trovões, mais vento"
              />
            </div>

            <div className="field">
              <div className="field-head">
                <span className="field-label">Sensação</span>
                <span className="field-hint mono">Alvo {activeSensMeta.targetLufs}</span>
              </div>
              <div className="sensation-grid">
                {SENSATIONS.map((s) => {
                  const active = sensation === s.id;
                  return (
                    <button
                      key={s.id}
                      type="button"
                      className={`sensation-card ${active ? "active" : ""}`}
                      onClick={() => {
                        userPickedSensationRef.current = true;
                        setSensation(s.id);
                      }}
                    >
                      <span className="sensation-title">
                        <span className="sensation-icon">
                          <Icon name={s.icon} size={16} />
                        </span>
                        {s.label}
                        <span className="sens-dot" style={{ background: s.color }} />
                      </span>
                      <span className="sensation-note">{s.note}</span>
                    </button>
                  );
                })}
              </div>
            </div>

            <div className="intake-controls-row">
              <div className="field">
                <span className="field-label">Intensidade</span>
                <AppleSegmented fullWidth size="sm" ariaLabel="Intensidade" value={intensity} options={INTENSITIES} onChange={setIntensity} />
              </div>
              <div className="field">
                <span className="field-label">Duração</span>
                <AppleSegmented fullWidth size="sm" ariaLabel="Duração" value={durationSec} options={DURATIONS} onChange={setDurationSec} />
              </div>
            </div>
          </div>

          <div className="intake-col intake-side">
            <div className="panel scene-plan-card">
              <div className="panel-head">
                <span className="panel-title">Plano de cena</span>
                {scenePlan && (
                  <span className="field-hint mono">
                    {envModeLabel(scenePlan.environment_mode, scenePlan.suggested_occlusion_pct)}
                  </span>
                )}
              </div>
              {scenePlan ? (
                <>
                  <p className="scene-summary">{scenePlan.acoustic_summary}</p>
                  <div className="tag-list">
                    {scenePlan.included_elements.map((el) => (
                      <span key={`inc-${el}`} className="tag">
                        <Icon name="check" size={12} /> {el.replace(/_/g, " ")}
                      </span>
                    ))}
                    {scenePlan.excluded_elements.map((el) => (
                      <span key={`exc-${el}`} className="tag tag-excluded">
                        <Icon name="x" size={12} /> sem {el.replace(/_/g, " ")}
                      </span>
                    ))}
                  </div>
                  {scenePlan.act_blueprint.length > 0 && (
                    <ol className="blueprint-list">
                      {scenePlan.act_blueprint.slice(0, 5).map((act, idx) => (
                        <li key={idx}>{act}</li>
                      ))}
                    </ol>
                  )}
                </>
              ) : (
                <p className="scene-summary muted">Lendo a descrição…</p>
              )}
              {analysisError && <div className="field-warning">{analysisError}</div>}
            </div>

            <div className="panel">
              <div className="panel-head">
                <span className="panel-title">Acervo</span>
                <span className="field-hint">
                  <Icon name="lock" size={12} /> Somente leitura
                </span>
              </div>
              <div className="vault-path mono" title={settings?.vault_roots?.[0]}>
                {settings?.vault_roots?.[0] ?? "Nenhuma pasta selecionada"}
              </div>
              <div className="vault-actions">
                <span className="vault-count mono">
                  {totalClips} gravações · {categories.length} categorias
                </span>
                <div className="btn-row">
                  <button type="button" className="btn" onClick={pickVaultDir}>
                    <Icon name="folder" size={14} /> Alterar
                  </button>
                  <button type="button" className="btn" disabled={scanning} onClick={() => refreshVault()}>
                    <Icon name="refresh" size={14} /> {scanning ? "Indexando…" : "Reindexar"}
                  </button>
                </div>
              </div>
              {scanning && scanProgress && (
                <div className="scan-progress">
                  <div className="progress-track">
                    <div
                      className="progress-fill"
                      style={{ width: `${Math.round((scanProgress.done / Math.max(1, scanProgress.total)) * 100)}%` }}
                    />
                  </div>
                  <div className="field-hint mono">
                    {scanProgress.done}/{scanProgress.total} · {scanProgress.current}
                  </div>
                </div>
              )}
              <div className="cat-grid">
                {categories.map((c) => (
                  <div key={c.category} className="cat-item">
                    <span>{c.category}</span>
                    <span className="mono">
                      {c.count} · {fmtDur(c.total_duration_sec)}
                    </span>
                  </div>
                ))}
                {categories.length === 0 && <div className="field-hint">Reindexe para catalogar suas gravações</div>}
              </div>
            </div>

            <div className="intake-cta">
              <p className="field-hint">
                Cada vídeo recebe uma direção nova. O Revisor compara com os vídeos anteriores antes de compor.
              </p>
              <button
                type="button"
                className="btn btn-primary btn-lg"
                disabled={!title.trim() || busyStart || totalClips === 0 || describing}
                onClick={handleStart}
              >
                {busyStart ? "Montando a equipe…" : `Compor ${Math.round(durationSec / 3600)}h`}
              </button>
            </div>
          </div>
        </section>

        <StudioRecents onOpenLegacy={openProjectBySlug} onOpenRain={onOpenRain} />
      </main>
    </div>
  );
}
