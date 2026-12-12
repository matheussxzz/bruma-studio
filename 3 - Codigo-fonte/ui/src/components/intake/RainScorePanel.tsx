import { StudioAiStatus } from "./StudioAiStatus";
import { StudioRecents, StudioVaultPanel, projectsChanged, type SavedRainProject } from "./StudioLibrary";
import { RainCreativeBrief, withSensation } from "./RainCreativeBrief";
import { useStudio } from "../../stores/studioStore";
import { useEffect, useMemo, useRef, useState, type CSSProperties } from "react";
import { ProjectStateStore, projectFromScene, sceneFromProject, protectable, useProjectState, type LockPath, type ProjectState } from "./rainProjectState";
import { convertFileSrc, invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { save } from "@tauri-apps/plugin-dialog";
import { Dial, RainCanvas, XYPad } from "./RainControls";
import { RainDirector } from "./RainDirector";
import { RainMixWorkspace, type RainPlayback } from "./RainMixWorkspace";
import { version } from "../../../package.json";
import { actNames, bands, clamp, clock, defaultMaster, defaultPosition, factory, libraryScene, neutralTone, presetNames, proceduralScene, resizeScene, setSlot, slotFile, type Key, type Position, type Scene, type Slot } from "./rainScoreModel";
import { useRainAudition, type RainSample } from "./useRainAudition";
import "./rainStudio.css";
import { NewProjectDialog } from "../home/NewProjectDialog";

type LibraryFile = { file: string; category: string };
type Theme = "system" | "light" | "dark";
const slots = {
  close: /telhad|janela|barraca|superf|roof/,
  space: /vento|floresta|natureza|animais|agua|mar/,
  distant: /floresta|natureza|chuva|agua|mar/,
  thunder: /trovoadas|thunder/,
  ir: /(?:^|\/)(?:irs?|impulsos|impulse|reverb)(?:\/|$)/,
};
const fileName = (value: string) => value.split(/[\\/]/).at(-1)?.replace(/\.[^.]+$/, "") ?? value;

function FilePicker({ name, slot, scene, files, onChange, disabled }: {
  name: string; slot: Slot; scene: Scene; files: LibraryFile[]; onChange: (path: string) => void; disabled?: boolean;
}) {
  const value = slotFile(scene, slot);
  const pattern = slots[slot];
  const found = files.filter(item => pattern.test(slot === "ir" ? item.file.toLowerCase() : item.category.toLowerCase()));
  const choices = [...new Set([...(value ? [value] : []), ...found.map(item => item.file)])];
  const at = choices.indexOf(value);
  return <div className="rain-file-line">
    <button type="button" aria-label={name + " anterior"} disabled={disabled || choices.length < 2} onClick={() => onChange(choices[(at + choices.length - 1) % choices.length])}>‹</button>
    <select title={value} aria-label={name} disabled={disabled} value={value} onChange={event => onChange(event.target.value)}>
      <option value="">{slot === "ir" ? "Resposta nativa" : "Selecionar gravação"}</option>
      {choices.map(file => <option key={file} value={file}>{fileName(file)}</option>)}
    </select>
    <button type="button" aria-label={name + " seguinte"} disabled={disabled || choices.length < 2} onClick={() => onChange(choices[(at + 1) % choices.length])}>›</button>
  </div>;
}

function PreviewAudioCard({ sample, index, onPlay }: {
  sample: RainSample; index: number; onPlay: (node: HTMLAudioElement) => void;
}) {
  const audio = useRef<HTMLAudioElement>(null);
  const [current, setCurrent] = useState(0);
  const [duration, setDuration] = useState(0);
  const [playing, setPlaying] = useState(false);
  const [failed, setFailed] = useState(false);
  const time = (seconds: number) => {
    const whole = Math.floor(seconds);
    return Math.floor(whole / 60) + ":" + String(whole % 60).padStart(2, "0");
  };
  return <article className="rain-preview-player">
    <audio ref={audio} preload="metadata" src={convertFileSrc(sample.path)}
      onLoadedMetadata={event => setDuration(Number.isFinite(event.currentTarget.duration) ? event.currentTarget.duration : 0)}
      onTimeUpdate={event => setCurrent(event.currentTarget.currentTime)}
      onPlay={event => { setPlaying(true); onPlay(event.currentTarget); }}
      onPause={() => setPlaying(false)} onEnded={() => setPlaying(false)} onError={() => setFailed(true)} />
    <div className="rain-preview-player-head">
      <button type="button" disabled={failed} className="rain-preview-play"
        aria-label={(playing ? "Pausar" : "Ouvir") + " trecho " + (index + 1)}
        onClick={() => {
          if (audio.current?.paused) void audio.current.play().catch(() => setFailed(true));
          else audio.current?.pause();
        }}>{playing ? "Ⅱ" : "▶"}</button>
      <div className="rain-preview-player-info">
        <strong title={sample.path.split(/[\\/]/).at(-1)}>{sample.path.split(/[\\/]/).at(-1) || ("Trecho " + (index + 1))}</strong>
        <span>{failed ? "Prévia indisponível" : clock(sample.start_seconds) + " · WAV · " + sample.integrated_lufs.toFixed(1) + " LUFS · " + sample.true_peak_dbtp.toFixed(1) + " dBTP"}</span>
      </div>
    </div>
    <div className="rain-preview-player-progress">
      <input type="range" min={0} max={duration || 1} step={0.05} value={Math.min(current, duration)}
        disabled={failed || duration === 0} aria-label={"Posição no trecho " + (index + 1)}
        aria-valuetext={time(current) + " de " + time(duration)} onChange={event => {
          const next = Number(event.target.value);
          if (audio.current) audio.current.currentTime = next;
          setCurrent(next);
        }} />
      <span>{time(current)} / {time(duration)}</span>
    </div>
  </article>;
}

export function RainScorePanel({ onBack, initialId, mix, newProject, onNewDone, onHome }: {
  onBack: () => void;
  /** Aberto pelo Início: mostra o pop-up Novo projeto por cima do estúdio. */
  newProject?: "director" | "manual"; onNewDone?: (created: boolean) => void; onHome?: () => void;
  initialId?: string;
  mix?: RainPlayback & { toggle: () => void; backToScene: () => void };
}) {
  const [store] = useState(() => new ProjectStateStore(libraryScene));
  const { project, revision, canUndo, canRedo } = useProjectState(store);
  const scene = useMemo(() => sceneFromProject(project), [project]);
  const [editingBase, setEditingBase] = useState(false);
  const [lockPanel, setLockPanel] = useState(false);
  const [active, setActive] = useState(0);
  const advanced = !!scene.hybrid?.distant_spectral;
  const [theme, setTheme] = useState<Theme>(() => {
    const stored = localStorage.getItem("audion-rain-theme");
    return stored === "light" || stored === "dark" ? stored : "system";
  });
  const [files, setFiles] = useState<LibraryFile[]>([]);
  const [presetOpen, setPresetOpen] = useState(false);
  const [nameEdit, setNameEdit] = useState(false);
  const [directorOpen, setDirectorOpen] = useState(false);
  const [samples, setSamples] = useState<RainSample[]>([]);
  const [busy, setBusy] = useState(false);
  const [savingProject, setSavingProject] = useState(false);
  const [projectId, setProjectId] = useState<string>();
  const [projectName, setProjectName] = useState("Sem título");
  const [projectFolder, setProjectFolder] = useState("");
  const roots = useStudio(state => state.settings?.vault_roots);
  const scanning = useStudio(state => state.scanning);
  const openLegacy = useStudio(state => state.openProjectBySlug);
  const composingTimeline = useStudio(state => state.timelineComposition !== null);
  const mixTitle = useStudio(state => state.project?.info.title);
  const mixReady = useStudio(state => !!state.project?.edl);
  const lower = useRef<HTMLDivElement>(null);
  const [error, setError] = useState("");
  const [status, setStatus] = useState("");
  const [progress, setProgress] = useState<number>();
  const drumRef = useRef<HTMLDivElement>(null);
  const thunderPlayer = useRef<HTMLAudioElement>(null);
  const lastDistantTone = useRef(neutralTone);
  const hourDrag = useRef<{ y: number; seconds: number } | null>(null);
  const selection = Math.min(active, scene.automation_keyframes.length - 1);
  const activeKey = scene.automation_keyframes[selection];
  const key = editingBase ? { time_sec: 0, rainfall: project.baseState.rainfall, spectral: project.baseState.spectral, environment: project.baseState.environment } : activeKey;
  const master = scene.hybrid?.master ?? defaultMaster;
  const storm = scene.selected_assets?.rare_events?.[0];
  const payload = JSON.stringify(project);
  const audition = useRainAudition(JSON.stringify(scene), activeKey.time_sec);
  const lastError = error || audition.error;
  const isHybrid = scene.engine === "hybrid";

  useEffect(() => {
    let disposed = false;
    void invoke<LibraryFile[]>("rain_library_files").then(items => { if (!disposed) setFiles(items); }).catch(() => {});
    return () => { disposed = true; };
  }, [roots, scanning]);

  function update(next: Scene) {
    store.editScene(next);
    setSamples([]);
    setStatus("");
    setError("");
  }
  function choose(next: Scene) {
    const preset = projectFromScene(next);
    preset.locks = project.locks;
    store.replace(preset);
    setSamples([]);
    setStatus("");
    setError("");
    setActive(0);
    setEditingBase(false);
    lastDistantTone.current = next.hybrid?.distant_spectral ?? neutralTone;
    setPresetOpen(false);
  }
  function editKey(change: Partial<Key>) {
    if (editingBase && change.time_sec === undefined) {
      store.editBase(change);
      setSamples([]);
      return;
    }
    update({ ...scene, automation_keyframes: scene.automation_keyframes.map((entry, i) => i === selection ? { ...entry, ...change } : entry) });
  }
  function setMaster(change: Partial<typeof defaultMaster>) {
    update({
      ...scene, engine: "hybrid", selected_assets: isHybrid ? scene.selected_assets : {},
      hybrid: { ...scene.hybrid, master: { ...master, ...change } },
    });
  }
  function setDuration(next: number) {
    try {
      const resized = resizeScene(scene, clamp(Math.round(next), 900, 86400));
      if (resized.hybrid?.ir_changes?.some((change, i, all) => all.slice(0, i).some(prev => prev.slot === change.slot && change.at_seconds - prev.at_seconds < .1))) {
        setError("Essa duração aproxima duas trocas de IR. Ajuste as trocas na cena.");
        return;
      }
      store.dispatch([{ op: "set", path: ["meta", "durationSeconds"], value: resized.duration_seconds }], "user");
      setSamples([]);
      setStatus("");
      setError("");
    } catch (cause) { setError(String(cause)); }
  }
  useEffect(() => {
    const element = drumRef.current;
    const rotate = (event: WheelEvent) => {
      event.preventDefault();
      const hour = (event.target as HTMLElement).getAttribute("aria-label") === "Horas";
      setDuration(scene.duration_seconds - Math.sign(event.deltaY) * (hour ? 3600 : 60));
    };
    element?.addEventListener("wheel", rotate, { passive: false });
    return () => element?.removeEventListener("wheel", rotate);
  });
  async function listenThunder() {
    if (!storm) return;
    try {
      const path = await invoke<string>("audition_rain_thunder", { file: storm.file, cutoff: storm.lowpass_hz, gainDb: storm.gain_db });
      if (thunderPlayer.current) {
        thunderPlayer.current.src = convertFileSrc(path) + "?v=" + Date.now();
        await thunderPlayer.current.play();
      }
    } catch (cause) { setError(String(cause)); }
  }
  async function loadProject(id: string, active = () => true) {
    setBusy(true);
    setError("");
    audition.stop();
    try {
      const raw = await invoke<string>("open_rain_workspace", { id });
      if (!active()) return;
      const document = JSON.parse(raw) as ProjectState;
      store.replace(document);
      setProjectId(id);
      setSamples([]);
      setActive(0);
      setEditingBase(false);
      setStatus("Projeto aberto.");
    } catch (cause) { if (active()) setError(String(cause)); }
    finally { if (active()) setBusy(false); }
  }

  useEffect(() => {
    if (!initialId) return;
    let current = true;
    void loadProject(initialId, () => current);
    return () => { current = false; };
    // O ID inicial pertence à navegação de abertura do estúdio.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [initialId]);

  async function persistProject() {
    const saved = await invoke<SavedRainProject>("save_rain_workspace", { id: projectId, json: payload });
    setProjectId(saved.id);
    window.dispatchEvent(new Event(projectsChanged));
  }

  async function saveProject() {
    if (savingProject) return;
    setSavingProject(true);
    setError("");
    try {
      await persistProject();
      setStatus("Projeto salvo.");
    } catch (cause) { setError(String(cause)); }
    finally { setSavingProject(false); }
  }

  const activePreview = useRef<HTMLAudioElement | null>(null);

  async function previews() {
    setError("");
    setStatus("");
    setBusy(true);
    audition.stop();
    try { setSamples(await invoke<RainSample[]>("preview_rain_score", { json: payload })); }
    catch (cause) { setError(String(cause)); }
    finally { setBusy(false); }
  }
  async function render() {
    setBusy(true);
    setError("");
    setStatus("");
    audition.stop();
    let unlisten: (() => void) | undefined;
    try {
      await invoke("validate_rain_score", { json: payload });
      const destination = await save({ defaultPath: project.meta.loopTailSeconds ? "Cena de chuva - loop.flac" : "Cena de chuva.flac",
        filters: [{ name: "Áudio FLAC", extensions: ["flac"] }] });
      if (!destination) return;
      unlisten = await listen<number>("rain-export-progress", event => setProgress(event.payload));
      setProgress(0);
      const result = await invoke<RainSample>("export_rain_score", { json: payload, destination, loopTailSeconds: project.meta.loopTailSeconds ?? null });
      setStatus("Exportado em " + result.path);
      try { await persistProject(); }
      catch (cause) { setStatus("Áudio exportado em " + result.path + ". Falha ao salvar o projeto: " + String(cause)); }
    } catch (cause) { setError(String(cause)); }
    finally { unlisten?.(); setProgress(undefined); setBusy(false); }
  }

  function position(slot: "close" | "space" | "distant") {
    const current = scene.hybrid?.[slot] ?? defaultPosition;
    const change = (updatePosition: Partial<Position>) => update({
      ...scene, engine: "hybrid", selected_assets: isHybrid ? scene.selected_assets : {},
      hybrid: { ...scene.hybrid, [slot]: { ...current, ...updatePosition } },
    });
    return <div className="rain-position">
      <Dial label="Width" value={current.width} min={0} max={2} step={.05} initial={1} onChange={width => change({ width })} />
      <Dial label="Pan" value={current.pan} min={-1} max={1} step={.05} initial={0} onChange={pan => change({ pan })} />
      {slot === "close" && <Dial label="Drops" value={key.environment.drops} min={0} max={1} step={.02} initial={.6} onChange={drops => editKey({ environment: { ...key.environment, drops } })} />}
    </div>;
  }
  const picker = (name: string, slot: Slot, disabled?: boolean) => <FilePicker name={name} slot={slot} scene={scene} files={files} disabled={disabled} onChange={file => update(setSlot(scene, slot, file))} />;
  const hours = Math.floor(scene.duration_seconds / 3600);
  const minutes = Math.floor(scene.duration_seconds / 60) % 60;

  return <main className="rain-screen">
    <section className={"rain-studio rain-theme-" + theme} aria-label="Estúdio de chuva" ref={audition.scope} hidden={!!newProject && !mix}
      onPointerDownCapture={event => {
        if ((event.target as HTMLElement).closest(".rain-pad, .rain-dial, .rain-drum, input[type=range]")) store.beginGesture();
      }}
      onPointerUpCapture={() => store.endGesture()} onPointerCancelCapture={() => store.endGesture()}
      onKeyDown={event => {
        if (event.key === "Escape") { setPresetOpen(false); }
        if (busy || !(event.ctrlKey || event.metaKey) || (event.target as HTMLElement).matches("textarea,input:not([type=range])")) return;
        const key = event.key.toLowerCase();
        if (mix) {
          if (key === "z" && !event.shiftKey && mixReady) {
            event.preventDefault(); event.stopPropagation();
            void useStudio.getState().undoEdl().catch(cause => setError(String(cause)));
          }
          return;
        }
        if (key === "z" || key === "y") {
          event.preventDefault(); event.stopPropagation();
          if (key === "y" || event.shiftKey) store.redo(); else store.undo();
          setSamples([]);
        }
      }}>
      {/* Na mixagem a barra de controle fica dentro do RainMixWorkspace. */}
      {!mix && <header className="rain-header">
        <RainCanvas density={key.rainfall.density} intensity={key.rainfall.intensity} />
        <div className="rain-brand" role={onHome ? "button" : undefined} tabIndex={onHome ? 0 : undefined} title={onHome ? "Voltar ao Início" : undefined}
          onClick={() => { if (onHome && !busy && !composingTimeline) { audition.stop(); onHome(); } }}
          onKeyDown={event => { if (onHome && event.key === "Enter") onHome(); }}><img className="rain-brand-icon" src="/bruma.png" alt="" /><div><strong>Bruma Studio <small className="rain-brand-version">v{version}</small></strong><small>Estúdio de chuva</small></div></div>
        <button type="button" className="rain-audio" aria-pressed={audition.enabled} disabled={busy} onClick={audition.toggle}>
          <i />{audition.pending ? "Preparando áudio…" : audition.enabled ? "Áudio ligado" : "Ouvir ato"}
        </button>
        {<div className="rain-scene-picker">
          {nameEdit ? <input autoFocus value={scene.project_title} aria-label="Nome da cena" onBlur={() => setNameEdit(false)}
            onKeyDown={event => { if (event.key === "Enter") setNameEdit(false); }} onChange={event => update({ ...scene, project_title: event.target.value })} /> :
            <button type="button" className="rain-scene-button" aria-expanded={presetOpen} disabled={busy} onClick={() => setPresetOpen(!presetOpen)} title={scene.project_title}>{scene.project_title || "Nome da cena"} <span>⌄</span></button>}
          <button type="button" title="Renomear cena" aria-label="Renomear cena" disabled={busy} onClick={() => setNameEdit(true)}>✎</button>
          {presetOpen && <div className="rain-preset-popover">
            <div className="rain-preset-special">
              <button type="button" onClick={() => choose(resizeScene(libraryScene, scene.duration_seconds))}>Cena do acervo</button>
              <button type="button" onClick={() => choose({ ...resizeScene(proceduralScene, scene.duration_seconds), engine: "procedural", selected_assets: {}, smart_gain: true })}>Cena procedural</button>
            </div>
            <div className="rain-preset-grid">{presetNames.map((name, i) => <button type="button" key={name} onClick={() => choose(factory(i, scene.duration_seconds, files))}>{name}</button>)}</div>
          </div>}
        </div>}
        <div className="rain-header-tools">
          <StudioAiStatus />
          {<>
            <button type="button" aria-expanded={lockPanel} onClick={() => setLockPanel(!lockPanel)}>Proteções {project.locks.lockedPaths.length || ""}</button>
            <button type="button" aria-expanded={directorOpen} disabled={composingTimeline} onClick={() => setDirectorOpen(!directorOpen)}>Diretor de som</button>
          </>}
          <select aria-label="Tema" value={theme} onChange={event => { const next = event.target.value as Theme; setTheme(next); localStorage.setItem("audion-rain-theme", next); }}>
            <option value="system">Sistema</option><option value="dark">Escuro</option><option value="light">Claro</option>
          </select>
          {<button type="button" disabled={busy || savingProject || composingTimeline} onClick={() => { audition.stop(); onBack(); }}>Criação clássica</button>}
        </div>
      </header>}
      {mix ? <>
        <RainMixWorkspace playback={mix} theme={theme} title={mixTitle} ready={!!mixReady}
          onHome={onHome && (() => { if (!busy && !composingTimeline) { audition.stop(); onHome(); } })}
          onBackToScene={mix.backToScene}
          onTheme={next => { setTheme(next); localStorage.setItem("audion-rain-theme", next); }}
          rainProjectDir={projectFolder || undefined}
          onAfterAmbientImport={async (result) => {
            if (result.attachedMode === "rain") {
              window.dispatchEvent(new Event(projectsChanged));
              if (projectId) await loadProject(projectId).catch(() => {});
            }
          }} />
        {error && <p className="rain-mix-error" role="alert">{error}</p>}
      </> : <>
      <div className="rain-scroll">
        {lockPanel && <section className="rain-protections" aria-label="Proteções contra mudanças da IA">
          <h3>Proteger da IA</h3>
          <div>{Object.entries(protectable).map(([path, label]) => <button type="button" key={path}
            aria-pressed={project.locks.lockedPaths.includes(path)} onClick={() => store.toggleLock(path as LockPath)}>{label}</button>)}</div>
        </section>}
        <fieldset className="rain-editable" disabled={busy}>
          <div className="rain-columns">
            <section className="rain-panel rain-environment" aria-label="Ambiente">
              <div className="rain-panel-head"><h3>Ambiente</h3><span>{isHybrid ? "Híbrido" : "Procedural"}</span></div>
              <div className="rain-environment-grid">
                <div>
                  <div className="rain-slot"><div className="rain-slot-title"><strong>Distant</strong><div className="rain-segments"><button type="button" aria-pressed={!advanced} onClick={() => {
                    lastDistantTone.current = scene.hybrid?.distant_spectral ?? lastDistantTone.current;
                    update({ ...scene, hybrid: { ...scene.hybrid, distant_spectral: undefined } });
                  }}>Normal</button><button type="button" aria-pressed={advanced} onClick={() => {
                    update({ ...scene, engine: "hybrid", selected_assets: isHybrid ? scene.selected_assets : {}, hybrid: { ...scene.hybrid, distant_spectral: lastDistantTone.current } });
                  }}>Advanced</button></div></div>
                  {picker("Gravação Distant", "distant")}
                  <div className="rain-distant-controls">{advanced ? <div className="rain-mini-pads">{Object.entries(bands).map(([field, title]) => {
                    const name = field as keyof typeof bands;
                    const tone = scene.hybrid?.distant_spectral ?? neutralTone;
                    return <XYPad key={name} title={title} x="Timbre" y="Intensidade" compact value={tone[name]} onChange={pair => update({ ...scene, hybrid: { ...scene.hybrid, distant_spectral: { ...tone, [name]: pair } } })} />;
                  })}</div> : position("distant")}</div></div>
                  <div className="rain-slot"><div className="rain-slot-title"><strong>Space</strong><span>Ambiência</span></div>{picker("Gravação Space", "space")}{picker("Resposta ao impulso Space", "ir", !slotFile(scene, "space"))}{position("space")}</div>
                </div>
                <label className="rain-blend"><span>Blend</span><small>Space</small><input aria-label="Blend bipolar" type="range" min={-1} max={1} step={.01} value={key.environment.blend} onChange={event => editKey({ environment: { ...key.environment, blend: +event.target.value } })} /><small>Distant</small><output>{key.environment.blend.toFixed(2)}</output></label>
              </div>
              <div className="rain-slot"><div className="rain-slot-title"><strong>Close</strong><span>Superfície</span></div>{picker("Gravação Close", "close")}{position("close")}</div>
              <div className="rain-slot rain-thunder">
                <div className="rain-slot-title"><strong>Trovões</strong><span>{storm ? storm.max_occurrences + " eventos" : "Sem eventos"}</span></div>
                {picker("Gravação de trovão", "thunder")}
                {storm && <div className="rain-thunder-values">
                  <label>Eventos <input type="number" min={0} max={16} value={storm.max_occurrences} onChange={event => {
                    const events = scene.selected_assets?.rare_events ?? [];
                    update({ ...scene, selected_assets: { ...scene.selected_assets, rare_events: [{ ...storm, max_occurrences: Math.round(clamp(+event.target.value, 0, 16)) }, ...events.slice(1)] } });
                  }} /></label>
                  <label>Corte <input type="number" min={100} max={20000} step={20} value={storm.lowpass_hz} onChange={event => {
                    const events = scene.selected_assets?.rare_events ?? [];
                    update({ ...scene, selected_assets: { ...scene.selected_assets, rare_events: [{ ...storm, lowpass_hz: clamp(+event.target.value, 100, 20000) }, ...events.slice(1)] } });
                  }} /> Hz</label>
                </div>}
                {storm && <button className="rain-thunder-audition" type="button" onClick={() => void listenThunder()}>Ouvir trovão</button>}
                <audio ref={thunderPlayer} hidden preload="none" />
              </div>
            </section>

            <section className="rain-panel rain-rainfall" aria-label="Chuva">
              <div className="rain-panel-head"><h3>Chuva</h3><span>{editingBase ? "Base da cena" : (project.timeline.acts[selection]?.name ?? "Ato " + (selection + 1)) + " · " + clock(key.time_sec)}</span></div>
              <div className="rain-segments rain-base-select"><button type="button" aria-pressed={!editingBase} onClick={() => setEditingBase(false)}>Ato selecionado</button><button type="button" aria-pressed={editingBase} onClick={() => setEditingBase(true)}>Base da cena</button></div>
              <div className="rain-main-pads">
                <XYPad title="Precipitação" x="Densidade" y="Intensidade" value={[key.rainfall.density, key.rainfall.intensity]} onChange={([density, intensity]) => editKey({ rainfall: { ...key.rainfall, density, intensity } })} />
                <XYPad title="Perspectiva" x="Umidade" y="Distância" value={[key.rainfall.wetness, key.rainfall.distance]} onChange={([wetness, distance]) => editKey({ rainfall: { ...key.rainfall, wetness, distance } })} />
              </div>
              <div className="rain-spectral-head"><h4>Espectro da chuva</h4><span>Timbre × intensidade</span></div>
              <div className="rain-spectral-pads">{Object.entries(bands).map(([field, title]) => {
                const name = field as keyof typeof bands;
                return <XYPad key={name} title={title} x="Timbre" y="Intensidade" value={key.spectral[name]} onChange={pair => editKey({ spectral: { ...key.spectral, [name]: pair } })} />;
              })}</div>
              <div className="rain-listen-note">{audition.enabled ? "Escuta do ato · trecho nativo atualizado após os ajustes" : "Ouvir ato gera um trecho nativo de 5 segundos"}</div>
            </section>

            <section className="rain-panel rain-global" aria-label="Saída">
              <div className="rain-panel-head"><h3>Saída</h3><span>Estéreo</span></div>
              <div className="rain-global-body">
                <div className="rain-global-dials">
                  <Dial label="High Pass" value={master.high_pass_hz} min={20} max={Math.min(2000, master.low_pass_hz - 1)} step={1} logarithmic initial={24} unit="Hz" onChange={high_pass_hz => setMaster({ high_pass_hz })} />
                  <Dial label="Low Pass" value={master.low_pass_hz} min={Math.max(500, master.high_pass_hz + 1)} max={20000} step={1} logarithmic initial={18000} unit="Hz" onChange={low_pass_hz => setMaster({ low_pass_hz })} />
                  <Dial label="Volume" value={master.volume_db} min={-36} max={12} step={.5} initial={0} unit="dB" onChange={volume_db => setMaster({ volume_db })} />
                </div>
                <div className="rain-meter" aria-label="Medidor estéreo da escuta">
                  <div className="rain-meter-labels" aria-hidden="true">{[0, -6, -12, -18, -24, -30, -36].map(value => <span key={value}>{value}</span>)}</div>
                  {["L", "R"].map((label, i) => <div key={label} className="rain-meter-channel"><output ref={el => { if (el) audition.bars.current[i] = el; }} aria-label={"Nível " + label}><i /><b /></output><span>{label}</span></div>)}
                </div>
              </div>
              <button type="button" aria-pressed={project.locks.lockedPaths.includes("baseState.global.highPassHz")} onClick={() => store.toggleLock("baseState.global.highPassHz")}>Proteger High Pass</button>
              <label className="rain-field">Inclinação <select value={master.slope_db_oct} onChange={event => setMaster({ slope_db_oct: +event.target.value })}><option value={12}>12 dB/oitava</option><option value={24}>24 dB/oitava</option></select></label>
              <button type="button" className="rain-smart" aria-pressed={!!scene.smart_gain} onClick={() => update({ ...scene, smart_gain: !scene.smart_gain })}><i />Smart Gain <span>{scene.smart_gain ? "Ligado" : "Desligado"}</span></button>
              <label className="rain-field">Alvo <input type="number" min={-35} max={-8} step={.5} value={scene.target_lufs} onChange={event => update({ ...scene, target_lufs: clamp(+event.target.value, -35, -8) })} /> LUFS</label>
            </section>
          </div>
          {directorOpen && !newProject && <RainDirector scene={scene} project={project} revision={revision} index={selection} files={files} onChange={(next, extras) => {
            const result = store.editScene(next, "ai", extras);
            if (result.changed) setSamples([]);
            const applied = store.getSnapshot().project;
            return { ...result, scene: sceneFromProject(applied), project: applied };
          }} onUndo={() => { store.undo(); setSamples([]); }} canUndo={canUndo}
          onCompose={audition.stop} onBrief={() => lower.current?.scrollIntoView({ block: "start", behavior: "smooth" })} />}

        </fieldset>

        {!!samples.length && <section className="rain-preview">
          <h3>Prévias geradas</h3>
          <div>{samples.map((sample, i) => <PreviewAudioCard key={sample.path} sample={sample} index={i} onPlay={player => {
            if (activePreview.current !== player) activePreview.current?.pause();
            activePreview.current = player;
          }} />)}</div>
          {!!samples[0].assets_used.length && <details><summary>Fontes da cena</summary><ul>{samples[0].assets_used.map((asset, i) => <li key={i}>{asset.role} · {asset.file}</li>)}</ul></details>}
        </section>}
        <div className="rain-home-sections" ref={lower}>
          <RainCreativeBrief sensation={project.meta.sensation} notes={project.meta.extraNotes ?? ""} target={scene.target_lufs}
            onNotes={text => store.dispatch([{ op: "set", path: ["meta", "extraNotes"], value: text }], "user")}
            onChoose={id => { store.editScene(withSensation(scene, id, files.find(file => /trovoadas/i.test(file.category))?.file), "user", { sensation: id }); setSamples([]); }}
            onDirector={() => { setDirectorOpen(true); window.requestAnimationFrame(() => lower.current?.closest(".rain-scroll")?.querySelector(".rain-director")?.scrollIntoView({ block: "nearest", behavior: "smooth" })); }} />
          <StudioVaultPanel />
          <StudioRecents rain onOpenRain={id => {
            if (!busy && !savingProject && !composingTimeline) return loadProject(id);
          }} onOpenLegacy={async slug => {
            if (busy || savingProject || composingTimeline) return;
            audition.stop();
            setBusy(true);
            try { await openLegacy(slug); }
            finally { setBusy(false); }
          }} />
        </div>
      </div>
      <fieldset className="rain-transport" disabled={busy}>
        <section className="rain-arrangement" aria-label="Duração e atos">
            <div className="rain-duration">
              <h3>Duração</h3>
              <div className="rain-drum" ref={drumRef} onPointerDown={event => {
                if ((event.target as HTMLElement).tagName === "INPUT") return;
                event.currentTarget.setPointerCapture(event.pointerId);
                hourDrag.current = { y: event.clientY, seconds: scene.duration_seconds };
              }} onPointerMove={event => {
                if (event.currentTarget.hasPointerCapture(event.pointerId) && hourDrag.current)
                  setDuration(hourDrag.current.seconds + Math.round((hourDrag.current.y - event.clientY) / 12) * 60);
              }}><input type="number" aria-label="Horas" min={0} max={24} value={hours} onChange={event => setDuration(+event.target.value * 3600 + minutes * 60)} /><span>h</span><input type="number" aria-label="Minutos" min={0} max={59} value={minutes} onChange={event => setDuration(hours * 3600 + +event.target.value * 60)} /><span>min</span></div>
              <div className="rain-hours">{[1, 3, 5, 7, 9, 11].map(hour => <button type="button" key={hour} aria-pressed={scene.duration_seconds === hour * 3600} onClick={() => setDuration(hour * 3600)}>{hour}h</button>)}</div>
              <label className="rain-loop-option">Looping <select value={project.meta.loopTailSeconds ?? 0}
                onChange={event => {
                  const seconds = Number(event.target.value);
                  store.dispatch([seconds ? { op: "set", path: ["meta", "loopTailSeconds"], value: seconds }
                    : { op: "remove", path: ["meta", "loopTailSeconds"] }], "user");
                }}>
                <option value={0}>Desligado</option><option value={180}>3 min finais</option><option value={300}>5 min finais</option>
              </select></label>
            </div>
            <div className="rain-acts">
              <div className="rain-panel-head"><h3>Atos</h3><span>{clock(scene.duration_seconds)}</span></div>
              <div className="rain-act-track">{scene.automation_keyframes.map((act, index) => {
                const end = scene.automation_keyframes[index + 1]?.time_sec ?? scene.duration_seconds;
                return <button type="button" key={index} title={clock(act.time_sec) + " até " + clock(end)} aria-pressed={index === selection} onClick={() => { setActive(index); setEditingBase(false); }}
                  style={{ flexGrow: Math.max(1, end - act.time_sec), "--amount": (act.rainfall.intensity * 85 + 12) + "%" } as CSSProperties}><b>{project.timeline.acts[index]?.name ?? actNames[index] ?? "Ato " + (index + 1)}</b><small>{clock(act.time_sec)}</small><i /></button>;
              })}</div>
              {selection > 0 && <label className="rain-act-start">Início de {actNames[selection] ?? "ato " + (selection + 1)}
                <input type="range" aria-label="Início do ato" min={scene.automation_keyframes[selection - 1].time_sec + .01}
                  max={(scene.automation_keyframes[selection + 1]?.time_sec ?? scene.duration_seconds) - .01} step={.01}
                  value={key.time_sec} onChange={event => editKey({ time_sec: +event.target.value })} />
                <span>{clock(key.time_sec)}</span>
              </label>}
            </div>
          </section>
      </fieldset>
      <footer className="rain-footer">
        <div className="rain-footer-files">
          <button type="button" disabled={busy || savingProject} onClick={() => void saveProject()}>{savingProject ? "Salvando…" : "Salvar projeto"}</button>
          <button type="button" onClick={() => lower.current?.scrollIntoView({ block: "start", behavior: "smooth" })}>Sensações, acervo e projetos</button>
          <button type="button" disabled={busy || !canUndo} onClick={() => { store.undo(); setSamples([]); }}>Desfazer</button>
          <button type="button" disabled={busy || !canRedo} onClick={() => { store.redo(); setSamples([]); }}>Refazer</button>
          <button type="button" disabled={busy || !isHybrid} onClick={() => update({ ...scene, hybrid: { ...scene.hybrid, seed: crypto.getRandomValues(new Uint32Array(1))[0] } })}>Variar textura</button>
        </div>
        <div className="rain-footer-actions">
          {progress !== undefined ? <><span role="status">{(progress * 100).toFixed(1)}%</span><progress value={progress} max={1} /><button type="button" onClick={() => void invoke("cancel_rain_export").catch(cause => setError(String(cause)))}>Cancelar render</button></> : <>
            <button type="button" disabled={busy} onClick={() => void previews()}>{busy ? "Processando…" : "Gerar 3 prévias"}</button>
            <button type="button" className="rain-primary" disabled={busy || savingProject || composingTimeline} onClick={() => void render()}>Renderizar FLAC</button>
          </>}
        </div>
        {(lastError || status) && <p className="rain-status" role={lastError ? "alert" : "status"}>{lastError || status}</p>}
      </footer>
      </>}
    </section>
    {newProject && !mix && <NewProjectDialog mode={newProject} name={projectName} onName={setProjectName}
      durationSeconds={scene.duration_seconds} onDuration={setDuration}
      location={projectFolder} onLocation={setProjectFolder}
      sensation={project.meta.sensation} notes={project.meta.extraNotes ?? ""}
      onSensation={id => { store.editScene(withSensation(scene, id, files.find(file => /trovoadas/i.test(file.category))?.file), "user", { sensation: id }); setSamples([]); }}
      onNotes={text => store.dispatch([{ op: "set", path: ["meta", "extraNotes"], value: text }], "user")}
      loopSeconds={project.meta.loopTailSeconds ?? 0}
      onLoop={seconds => store.dispatch([seconds ? { op: "set", path: ["meta", "loopTailSeconds"], value: seconds }
        : { op: "remove", path: ["meta", "loopTailSeconds"] }], "user")}
      onCancel={() => { audition.stop(); onNewDone?.(false); }}
      onCreate={() => {
        const name = projectName.trim();
        if (name && name !== "Sem título") update({ ...scene, project_title: name });
        onNewDone?.(true);
      }}>
      {(cancel,footer) => <RainDirector footer={footer} scene={scene} project={project} revision={revision} index={selection} files={files} onChange={(next, extras) => {
        const result = store.editScene(next, "ai", extras);
        if (result.changed) setSamples([]);
        const applied = store.getSnapshot().project;
        return { ...result, scene: sceneFromProject(applied), project: applied };
      }} onUndo={() => { store.undo(); setSamples([]); }} canUndo={canUndo}
      onCompose={audition.stop} onBrief={() => {}} onCancel={cancel}
      projectName={projectName.trim() && projectName.trim() !== "Sem título" ? projectName : undefined} location={projectFolder} />}
    </NewProjectDialog>}
  </main>;
}
