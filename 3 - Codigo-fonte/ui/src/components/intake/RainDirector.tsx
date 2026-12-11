import {DirectorStage} from "../../DirectorStage"
import { useEffect, useEffectEvent, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { open } from "@tauri-apps/plugin-dialog";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { api, isTauri } from "../../ipc/api";
import type { SoundDescription } from "../../ipc/types";
import { actNames, clamp, libraryScene, noPriorities, setSlot, type Key, type Priorities, type Scene } from "./rainScoreModel";
import { RainPriorities } from "./RainPriorities";
import { protectable, type LockPath, type ProjectState } from "./rainProjectState";
import { getProjectState, searchAudioFolders, setTimelineActs, swapEnvironmentAsset, type LibraryFile } from "./rainAgentTools";
import { StudioAiStatus, useStudioModel } from "./StudioAiStatus";
import { StudioWorkStatus } from "../apple/StudioWorkStatus";
import { useStudio } from "../../stores/studioStore";
import { SENSATIONS } from "./sensations";

type Measures = Partial<Record<"density" | "intensity" | "wetness" | "distance" | "drops" | "presence" | "blend" | "thunder" | "low_pass_hz" | "high_pass_hz", number>>;
type Reply = { response: string; patch: Measures; asset?: { slot: "close" | "space" | "distant" | "thunder"; assetId: string }; actStarts?: number[] };

function normalize(text: string) {
  return text.normalize("NFD").replace(/[\u0300-\u036f]/g, "").toLowerCase();
}

type VisualSurface = "canvas" | "house-glass";

/** Teto de gravações mandadas à IA por análise (o acervo atual tem ~550; o motor aceita o mesmo teto). */
const MAX_CATALOGUE = 1200;

const vehicle = /\b(?:car|cars|carros?|automovel|veiculo|vehicle|driving|traffic|trafego|transito|highway|para brisa|windshi\w*|windscreen)\b/;
const foreignSurface = /\b(?:janela|windows?|vidro|glass|telhados?|telhas?|roofs?|rooftop|concreto|concrete|barraca|tent\d*|lona|tarp|canvas)\b/;
// Superfícies que só entram se a cena falar delas: sem isso, "chuva forte" puxava
// gravações de barraca ou de dentro do carro para uma rua ou varanda.
const canvasSurface = /\b(?:barracas?|tent\d*|tents|lonas?|tarp|canvas|umbrella|guarda chuva)\b/;
const glassSurface = /\b(?:janelas?|windows?|glass|vidros?|windowpane)\b/;
function unmentionedSurface(path: string, sceneWords: string) {
  const name = recordingWords(path);
  // A pasta "janela" do acervo tem gravações variadas: o vidro só conta pelo nome do arquivo.
  const file = recordingWords(path.split(/[\\/]/).at(-1) ?? path);
  return (canvasSurface.test(name) && !canvasSurface.test(sceneWords)) || (vehicle.test(name) && !vehicle.test(sceneWords))
    || (glassSurface.test(file) && !glassSurface.test(sceneWords));
}

function recordingWords(path: string) {
  return normalize(path).replace(/[^a-z0-9]+/g, " ");
}

function surfaceRank(path: string, surface: VisualSurface) {
  const name = recordingWords(path.split(/[\\/]/).at(-1) ?? "");
  if (vehicle.test(name) || !/\b(?:rain\w*|chuva|garoa|drizzle)\b/.test(name)) return 0;
  if (surface === "canvas") {
    if (!/\b(?:canvas|tarp|lona)\b/.test(name)) return 0;
    return /^barraca\b/.test(recordingWords(path)) ? 2 : 1;
  }
  if (/\b(?:roof|telhado|ledge|sill|porch|open)\b/.test(name)) return 0;
  if (/\b(?:telhado|telha|roof)\b/.test(recordingWords(path))) return 0;
  if (/\b(?:glass|vidro)\b/.test(name)) return 3;
  if (name.includes("raininteriorwindow") || /\binterior\b/.test(name) && /\bwindows?\b/.test(name)) return 2;
  return /\b(?:windows?|janela)\b/.test(name) ? 1 : 0;
}

function localReply(prompt: string, key: Key, currentThunder: number): Reply | undefined {
  const t = normalize(prompt);
  const patch: Measures = {};
  if (/trovo|trova|thunder/.test(t)) patch.thunder = /sem |remov|tire/.test(t) ? 0 : /menos|pouc/.test(t) ? Math.max(0, currentThunder - 2) : Math.max(2, currentThunder + 2);
  if (/abaf|dentro|vidro|dorm|sono/.test(t)) Object.assign(patch, { low_pass_hz: /abaf|dentro|vidro/.test(t) ? 4300 : 11000, presence: .28, distance: .63, intensity: key.rainfall.intensity * .8 });
  if (/mais (forte|pesad|intens)|diluv/.test(t)) Object.assign(patch, { density: key.rainfall.density + .22, intensity: key.rainfall.intensity + .2 });
  if (/suav|garoa|menos (forte|chuva)|calm/.test(t)) Object.assign(patch, { density: key.rainfall.density * .64, intensity: key.rainfall.intensity * .7 });
  if (/telhado|cabana/.test(t)) Object.assign(patch, { drops: .76, distance: patch.distance ?? .32 });
  if (/floresta|mata|vento/.test(t)) patch.blend = /vento/.test(t) ? .55 : -.34;
  if (/umed|molhad|encharc|poca/.test(t)) patch.wetness = .83;
  if (/mais (distante|longe)/.test(t)) patch.distance = .78;
  const highPass = t.match(/(?:high pass|passa[ -]altas)(?:\s+em|\s+para)?\s+(\d+)/);
  if (highPass) patch.high_pass_hz = Number(highPass[1]);
  if (!Object.keys(patch).length) return undefined;
  return { patch, response: "Ajustes aplicados ao ato. Ouça a prévia para conferir a nova perspectiva." };
}

export function applyDirection(scene: Scene, keyIndex: number, patch: Measures): Scene | undefined {
  const key = scene.automation_keyframes[keyIndex];
  let next = { ...key, rainfall: { ...key.rainfall }, environment: { ...key.environment }, spectral: { ...key.spectral } };
  let adjusted = scene;
  let changed = false;
  for (const field of ["density", "intensity", "wetness", "distance"] as const) {
    const value = patch[field];
    if (typeof value === "number" && Number.isFinite(value)) { next.rainfall[field] = clamp(value); changed = true; }
  }
  for (const field of ["drops", "blend"] as const) {
    const value = patch[field];
    if (typeof value === "number" && Number.isFinite(value)) { next.environment[field] = clamp(value, field === "blend" ? -1 : 0); changed = true; }
  }
  if (typeof patch.presence === "number" && Number.isFinite(patch.presence)) {
    next = { ...next, spectral: { ...next.spectral, presence: [next.spectral.presence[0], clamp(patch.presence)] } };
    changed = true;
  }
  if (typeof patch.thunder === "number" && Number.isFinite(patch.thunder)) {
    const count = Math.round(clamp(patch.thunder, 0, 16));
    const file = adjusted.selected_assets?.rare_events?.[0]?.file ?? libraryScene.selected_assets?.rare_events?.[0]?.file;
    adjusted = setSlot(adjusted, "thunder", count ? file ?? "" : "");
    if (count && adjusted.selected_assets?.rare_events?.[0]) {
      adjusted.selected_assets.rare_events[0] = { ...adjusted.selected_assets.rare_events[0], max_occurrences: count };
    }
    changed = true;
  }
  if (typeof patch.low_pass_hz === "number" && Number.isFinite(patch.low_pass_hz)) {
    const master = adjusted.hybrid?.master ?? { high_pass_hz: 24, low_pass_hz: 18000, slope_db_oct: 12, volume_db: 0 };
    adjusted = { ...adjusted, engine: "hybrid", hybrid: { ...adjusted.hybrid, master: { ...master, low_pass_hz: clamp(patch.low_pass_hz, Math.max(500, master.high_pass_hz + 10), 20000) } } };
    changed = true;
  }
  if (typeof patch.high_pass_hz === "number" && Number.isFinite(patch.high_pass_hz)) {
    const master = adjusted.hybrid?.master ?? { high_pass_hz: 24, low_pass_hz: 18000, slope_db_oct: 12, volume_db: 0 };
    adjusted = { ...adjusted, engine: "hybrid", hybrid: { ...adjusted.hybrid, master: { ...master, high_pass_hz: clamp(patch.high_pass_hz, 20, Math.min(2000, master.low_pass_hz - 1)) } } };
    changed = true;
  }
  if (!changed) return undefined;
  return { ...adjusted, automation_keyframes: adjusted.automation_keyframes.map((entry, i) => i === keyIndex ? next : entry) };
}

export function RainDirector({ scene, project, revision, index, files, onChange, onUndo, canUndo, onBrief, onCompose, onCancel, projectName, location }: {
  scene: Scene; project: ProjectState; revision: number; index: number; files: LibraryFile[];
  onChange: (scene: Scene, extras?: Partial<ProjectState["meta"]>) => { changed: boolean; blocked: string[]; scene: Scene; project: ProjectState };
  onUndo: () => void; canUndo: boolean; onBrief: () => void; onCompose: () => void;
  /** Pop-up Novo projeto: botão Cancelar ao lado de Gerar áudio e nome escolhido para o projeto. */
  onCancel?: () => void; projectName?: string; location?: string;
}) {
  const [tab, setTab] = useState<"chat" | "image">("image");
  const [text, setText] = useState("");
  const [chat, setChat] = useState<{ from: string; body: string }[]>([]);
  const [busy, setBusy] = useState(false);
  const [startingComposition, setStartingComposition] = useState(false);
  const [image, setImage] = useState<{ path: string; preview: string }>();
  const [title, setTitle] = useState(project.meta.videoTitle);
  const [narrative, setNarrative] = useState(project.meta.soundNarrative);
  const [error, setError] = useState("");
  const [layerMap, setLayerMap] = useState<SoundDescription["layer_map"]>();
  // Prioridades opcionais só deste projeto (vazias por padrão). Ficam no próprio projeto:
  // abrir outro projeto traz as dele (ou nenhuma), e salvar o projeto as guarda.
  const priorities: Priorities = project.meta.priorities ?? noPriorities;
  const setPriorities = (next: Priorities) => { onChange(scene, { priorities: next }); };
  const analyzedPriorities = useRef("");
  const hasPriorities = priorities.folders.length > 0 || priorities.pinned.length > 0;
  const basePin = priorities.pinned.find(pin => pin.role === "base")?.file;
  const previousSuggestion = useRef("");
  const analysisRun = useRef(0);
  const [quickPreview, setQuickPreview] = useState(false);
  const [dragOver, setDragOver] = useState(false);
  const appliedVisual = useRef(false);
  const [actPlan, setActPlan] = useState<{ starts: number[]; duration: number }>();
  const [modelMode, setModelMode] = useState<"local" | "configured">("configured");
  const configured = useStudioModel(tab === "image" ? "descritor_imagem" : "chat");
  const openSettings = useStudio(state => state.setSettingsOpen);
  const createAndCompose = useStudio(state => state.createAndCompose);
  const composeWithInternalEngine = useStudio(state => state.composeWithInternalEngine);
  const composition = useStudio(state => state.timelineComposition);
  const compositionError = useStudio(state => state.timelineCompositionError);
  const hasCatalog = useStudio(state => state.categories.some(category => category.count > 0));
  const locked = busy || composition !== null;
  const sensation = SENSATIONS.find(preset => preset.id === project.meta.sensation);
  const latest = useRef({ scene, index });
  useEffect(() => { latest.current = { scene, index }; }, [scene, index]);
  useEffect(() => {
    setTitle(project.meta.videoTitle);
    setNarrative(project.meta.soundNarrative);
  }, [project.meta.videoTitle, project.meta.soundNarrative]);

  async function send(message: string) {
    const prompt = message.trim();
    if (!prompt || busy) return;
    setText("");
    setChat(old => [...old, { from: "Você", body: prompt }]);
    setBusy(true);
    const key = scene.automation_keyframes[index];
    const thunder = scene.selected_assets?.rare_events?.[0]?.max_occurrences ?? 0;
    try {
      const local = localReply(prompt, key, thunder);
      const note = project.meta.extraNotes?.trim();
      const request = note && note !== prompt ? prompt + "\nPreferência da cena: " + note : prompt;
      const remote = modelMode === "configured" && configured.available && !configured.mcp ?
        await invoke<Reply | null>("direct_rain_controls", { message: request, controls: getProjectState(project, scene, index, revision, files, prompt) }).catch(() => null) : null;
      if (latest.current.scene !== scene || latest.current.index !== index) {
        setChat(old => [...old, { from: "Diretor de som", body: "A cena mudou enquanto eu preparava a resposta. Envie o pedido novamente para o ato atual." }]);
        return;
      }
      const choice = remote ?? local;
      let updated = choice ? applyDirection(scene, index, choice.patch) ?? scene : scene;
      if (choice?.asset) updated = swapEnvironmentAsset(updated, choice.asset.slot, choice.asset.assetId, files);
      if (choice?.actStarts) updated = setTimelineActs(updated, choice.actStarts);
      const result = updated !== scene ? onChange(updated) : undefined;
      const response = result?.changed && choice ? choice.response : "Nenhum controle alterado.";
      const blocked = result?.blocked.map(path => protectable[path as LockPath] ?? path).join(", ");
      setChat(old => [...old, { from: remote ? "Diretor IA" : "Diretor local", body: blocked ? response + " Protegido: " + blocked + "." : response }]);
    } finally { setBusy(false); }
  }

  const [status,report]=useState("")
  const modelId=useStudio(s=>s.aiModels?.roles.find(r=>r.role==="descritor_imagem")?.model)
  const timing=useRef(0)
  const [estimate,eta]=useState(15)
  const signature=JSON.stringify([priorities,scene.duration_seconds,project.meta.extraNotes,sensation?.id,modelId])
  useEffect(()=>()=>{analysisRun.current++},[])
  async function analyze(path: string, showPreview = false) {
    setBusy(true);
    setError("");
    const run = ++analysisRun.current;
    let fullDone = false
    setQuickPreview(false); report("");setLayerMap(undefined);setActPlan(undefined)
    timing.current=Date.now()
    const key='bruma.eta.'+modelId
    eta(modelId==='studio-builtin'?2:Number(localStorage.getItem(key))||15)
    let gotQuick=false
    function measured(){const elapsed=Math.ceil((Date.now()-timing.current)/1000);localStorage.setItem(key,String(Math.max(1,Math.min(90,elapsed))))}
    let backup:Promise<void>|undefined
    try {
      if (showPreview) {
        const preview = await api.loadImagePreview(path);
        if(run!==analysisRun.current)return
        await new Promise<void>((ok,fail)=>{const img=new Image();img.onload=()=>ok();img.onerror=()=>fail(Error('Imagem inválida ou danificada.'));img.src=preview})
        if(run!==analysisRun.current)return
        setImage({ path, preview });
        setTitle("");
        setNarrative("");
        setLayerMap(undefined);
        setActPlan(undefined);
      }
      // O acervo inteiro vai para a IA, com a pasta antes do nome de cada arquivo. A ordem
      // dentro de cada pasta é sorteada a cada análise e as pastas se intercalam: nenhum
      // arquivo fica sempre no topo e nenhuma pasta domina a lista.
      const notes = project.meta.extraNotes?.trim() ?? "";
      // Prévia rápida em paralelo: título e narrativa aparecem em segundos, enquanto a
      // análise completa lê o acervo e monta o mapa de camadas.
      const quickNotes = [sensation ? "Sensação selecionada: " + sensation.label + "." : "", notes].filter(Boolean).join("\n");
      backup=api.analyzeSceneBrief({imagePath:path,description:notes,sensation:sensation?.id}).then(plan=>{
        if(run!==analysisRun.current||fullDone||gotQuick)return
        const words=(path.split(/[\\/]/).pop()+' '+notes).normalize('NFD').replace(/[\u0300-\u036f]/g,'').toLowerCase()
        const inside=plan.environment_mode==='indoor'
        const place=/barraca|lona/.test(words)?'na lona da barraca':/telhado|zinco/.test(words)?'no telhado':inside?'no vidro da janela':plan.forest_score>.30||/floresta|mata/.test(words)?'nas folhas da floresta':plan.environment_mode==='sheltered'?'na cobertura':'ao ar livre'
        const storm=sensation?.id==='tempestade'&&!/sem trova|sem trovo/.test(words)
        const hook=({dormir_profundo:'Descanse a mente',relaxar:'Relaxe depois do dia',acalmar:'Acalme os pensamentos',meditar:'Encontre sua calma',tempestade:'Desligue do dia',foco:'Concentre-se'} as Record<string,string>)[sensation?.id||'']||'Relaxe'
        setTitle((hook+' com chuva'+(storm?' e trovão':'')+' '+place+(plan.brightness_score<.35?' na noite escura':' ao cair da noite')).slice(0,100))
        setNarrative([inside?'Você escuta a chuva de dentro, com os agudos suavizados pela janela.':plan.environment_mode==='sheltered'?'Você ouve a chuva sob um abrigo, com a paisagem ao fundo.':'O ouvinte está ao ar livre, cercado pela chuva.', 'As gotas '+place+' formam a camada principal, com pequenas variações de distância.',plan.forest_score>.30?'Pingos espaçados escorrem das folhas entre as rajadas de chuva.':'Algumas gotas mais próximas atravessam a textura contínua.',storm?'A chuva ganha corpo e os trovões surgem a distâncias diferentes.':sensation?.id==='foco'?'O ritmo permanece estável ao longo da noite.':'Durante a noite, a chuva perde intensidade aos poucos.'].join(' '))
        report('Sugestão local · cores e pistas do nome do arquivo')
      }).catch(()=>{})
      if(modelId==='studio-builtin'){await backup;analyzedPriorities.current=signature;return}
      void api.describeImageQuick({ imagePath: path, notes: quickNotes, previousTitle: previousSuggestion.current })
        .then(quick => {
          if (analysisRun.current !== run || fullDone) return;
          gotQuick=true;measured();report("Prévia da IA · preparando camadas");setTitle(quick.title);
          setNarrative(quick.text);
          setQuickPreview(true);
        }).catch(() => {});
      const eligible = await eligibleRecordings("", notes, path);
      const available = files.filter(file => !eligible || eligible.has(file.file));
      const categories = new Map<string, string[]>();
      for (const { file, category } of available) {
        if (!categories.has(category)) categories.set(category, []);
        categories.get(category)?.push(file);
      }
      const groups = [...categories.values()].map(group => {
        const shuffled = [...group];
        for (let i = shuffled.length - 1; i > 0; i--) {
          const j = Math.floor(Math.random() * (i + 1));
          [shuffled[i], shuffled[j]] = [shuffled[j], shuffled[i]];
        }
        return shuffled;
      });
      const limit = Math.min(MAX_CATALOGUE, available.length);
      const recordings: string[] = [];
      const preferred=available.filter(a=>priorities.folders.includes(a.category)).map(a=>a.file)
      const first=priorities.pinned.map(p=>p.file)
      for (let i = 0; recordings.length < limit; i++) {
        for (const group of groups) if (group[i] && recordings.length < limit) recordings.push(group[i]);
      }
      const direction = [sensation ? "Sensação selecionada: " + sensation.label + "." : "", notes].filter(Boolean).join("\n");
      const result = await api.describeImageSound({ imagePath: path, notes: direction,
        visual: { durationSec: Math.round(scene.duration_seconds), previousTitle: previousSuggestion.current, recordings:[...new Set([...first,...preferred,...recordings])].slice(0,MAX_CATALOGUE),
          ...(hasPriorities ? { priorities } : {}) } });
      if(run!==analysisRun.current)return; analyzedPriorities.current=signature;
      if (!result.title || !result.layer_map || !result.act_starts?.length) {
        throw new Error("O Designer Visual não devolveu um título, atos e mapa de camadas para esta imagem.");
      }
      fullDone = true;
      setQuickPreview(false);
      if(!gotQuick)measured()
      report('Mapa de camadas pronto · '+(result.model||'IA de visão'))
      previousSuggestion.current = result.title;
      setTitle(result.title);
      setNarrative(result.text);
      setLayerMap(result.layer_map);
      setActPlan({ starts: result.act_starts ?? [], duration: scene.duration_seconds });
      appliedVisual.current = false;
    } catch (cause) {
      await backup
      if(run!==analysisRun.current)return
      fullDone=true;setQuickPreview(false)
      if(backup){analyzedPriorities.current=signature;report((gotQuick?'Prévia da IA':'Sugestão local')+' · mapa automático indisponível. O motor local pode montar as camadas.')}
      else setError(String(cause))
    } finally { if(run===analysisRun.current)setBusy(false) }
  }

  function loadImage(path: string) {
    if (!/\.(png|jpg|jpeg|webp)$/i.test(path)) { setError("Escolha uma imagem PNG, JPEG ou WebP."); return; }
    void analyze(path, true);
  }

  const acceptDroppedImage = useEffectEvent((path: string) => loadImage(path));

  useEffect(() => {
    if (tab !== "image" || locked || !isTauri()) return;
    let stop: (() => void) | undefined;
    let done = false;
    void getCurrentWebview().onDragDropEvent(({ payload }) => {
      setDragOver(payload.type === "enter" || payload.type === "over");
      if (payload.type === "drop" && payload.paths[0]) acceptDroppedImage(payload.paths[0]);
    }).then(dispose => { if (done) dispose(); else stop = dispose; });
    return () => { done = true; stop?.(); setDragOver(false); };
  }, [tab, locked]);

  async function eligibleRecordings(title: string, description: string, imagePath?: string) {
    if (!isTauri() || !hasCatalog) return undefined;
    return new Set(await invoke<string[]>("designer_eligible_recordings", { title, description, imagePath: imagePath ?? null }));
  }

  const visualPlace = recordingWords([layerMap?.posicao_ouvinte, narrative.split("\n\n", 1)[0]].filter(Boolean).join(" "));
  const visualSurface: VisualSurface | undefined = /\b(?:barraca|lona|tent|tarp)\b/.test(visualPlace) ? "canvas"
    : /\b(?:janela|vidro|windows?|glass)\b/.test(visualPlace) && !vehicle.test(visualPlace) ? "house-glass" : undefined;

  // Nome de ato vindo da cena (Designer Visual) quando o ato ainda tem o nome padrão;
  // um nome digitado pelo usuário sempre vence.
  function sceneActName(name: string, i: number) {
    const fromScene = layerMap?.nomes_atos?.[i]?.trim();
    const isDefault = !name.trim() || name === actNames[i] || name === "Ato " + (i + 1);
    return fromScene && isDefault ? fromScene : name;
  }

  function compositionDescription() {
    const intention = project.meta.extraNotes?.trim();
    return [narrative.trim(), intention ? "Pedidos extras: " + intention : "", layerMap && visualSurface ? "Sem sons de carro." : ""].filter(Boolean).join("\n\n");
  }

  async function generateAudio() {
    if (locked || !(title.trim()||projectName) || !hasCatalog) return;
    if(image && signature!==analyzedPriorities.current){setError('As opções mudaram. Reanalise a imagem antes de gerar.');return}
    setError("");
    setBusy(true);
    setStartingComposition(true);
    onCompose();
    try {
      const description = [projectName&&title.trim()?title.trim():"",compositionDescription()].filter(Boolean).join("\n");
      const imagePath = image?.path ?? project.meta.sourceImagePath;
      const eligible = layerMap ? await eligibleRecordings(title, description, imagePath) : undefined;
      const applied = layerMap && !appliedVisual.current ? applyVisual(eligible) : undefined;
      const compositionScene = applied?.scene ?? scene;
      const compositionProject = applied?.project ?? project;
      const closeFile = compositionScene.selected_assets?.close_surface?.file;
      if (layerMap && visualSurface && !basePin && (!closeFile || surfaceRank(closeFile, visualSurface) === 0 || (eligible && !eligible.has(closeFile)))) {
        throw new Error("A gravação da superfície está incompatível com a imagem ou as exclusões. Confira a proteção da gravação Close.");
      }
      const strongestAct = Math.max(...compositionScene.automation_keyframes.map(act => act.rainfall.intensity));
      const intensity = strongestAct < .45 ? "suave" : strongestAct > .75 ? "intensa" : "equilibrada";
      await createAndCompose({
        title: projectName?.trim() || title.trim(), description, imagePath: imagePath ?? null, sensation: sensation?.id, intensity,
        durationSec: Math.round(compositionScene.duration_seconds),
        loopTailSeconds: compositionProject.meta.loopTailSeconds ?? null,
        location: location || null,
        designerPlan: !layerMap&&!hasPriorities ? undefined : {
          scene: { ...compositionScene, project_title: title.trim() },
          act_names: compositionProject.timeline.enabled ? compositionProject.timeline.acts.map((act, i) => sceneActName(act.name, i)) : [],
          locked_paths: compositionProject.locks.lockedPaths,
          // Cada camada do mapa da narrativa vira uma faixa com os tempos e níveis pedidos.
          ...(layerMap ? { layer_map: layerMap } : {}),
          // Sons obrigatórios e pastas preferidas, só quando o usuário marcou algum.
          ...(hasPriorities ? { priorities } : {}),
        },
      }, { openWhenReady: true });
    } catch (cause) { setError(String(cause)); }
    finally { setBusy(false); setStartingComposition(false); }
  }

  async function useInternalEngine() {
    setError("");
    setBusy(true);
    try { await composeWithInternalEngine(); }
    catch (cause) { setError(String(cause)); }
    finally { setBusy(false); }
  }

  async function applyCurrentVisual() {
    setBusy(true);
    try {
      const eligible = await eligibleRecordings(title, compositionDescription(), image?.path ?? project.meta.sourceImagePath);
      applyVisual(eligible);
    } catch (cause) { setError(String(cause)); }
    finally { setBusy(false); }
  }

  useEffect(() => { appliedVisual.current = false; }, [project.meta.extraNotes]);

  function applyVisual(eligible?: Set<string>) {
    let next: Scene = { ...scene, project_title: title.trim() || scene.project_title };
    if (project.timeline.enabled && actPlan?.starts.length) {
      next.automation_keyframes = actPlan.starts.map((start, i) => {
        const key = scene.automation_keyframes[Math.min(i, scene.automation_keyframes.length - 1)];
        return {
          ...key,
          rainfall: { ...key.rainfall, ...layerMap?.curvas_chuva?.[i] },
          time_sec: start * scene.duration_seconds / actPlan.duration,
        };
      });
    }
    const keywords = normalize(narrative);
    const sceneWords = recordingWords([title, narrative, project.meta.extraNotes ?? ""].join(" "));
    const surface = visualSurface;
    const choices = files.filter(file => !eligible || eligible.has(file.file));
    if (layerMap || surface || /telhad|cabana|mata|floresta/.test(keywords)) {
      const used = new Set<string>();
      const layers = layerMap?.camadas.filter(layer => layer.tipo !== "evento") ?? [];
      const query = [narrative, ...layers.map(layer => layer.som)].join(" ");
      for (const slot of ["close", "space", "distant"] as const) {
        // Superfície principal escolhida pelo usuário: entra sem passar pelos filtros.
        if (slot === "close" && basePin) {
          next = setSlot(next, slot, basePin);
          used.add(basePin);
          continue;
        }
        if (slot === "close" && surface) {
          const indexed = eligible ? [...eligible] : choices.map(item => item.file);
          const matching = indexed.map(file => ({ file, rank: surfaceRank(file, surface) }))
            .filter(item => item.rank > 0);
          const best = Math.max(0, ...matching.map(item => item.rank));
          const options = matching.filter(item => item.rank === best);
          const selected = layers.find(layer => options.some(item => item.file === layer.arquivo));
          const candidate = selected?.arquivo ?? options.find(item => /\.wav$/i.test(item.file) && !item.file.includes("(USADO)"))?.file
            ?? options.find(item => !item.file.includes("(USADO)"))?.file ?? options[0]?.file;
          if (!candidate) throw new Error(surface === "canvas"
            ? "Nenhuma gravação de chuva na lona foi identificada no acervo."
            : "Nenhuma gravação compatível com chuva no vidro da casa foi identificada no acervo.");
          next = setSlot(next, slot, candidate);
          used.add(candidate);
          continue;
        }
        const candidates = choices.filter(item => !used.has(item.file) && (surface ? !foreignSurface.test(recordingWords(item.file)) : !unmentionedSurface(item.file, sceneWords)));
        const ranked = searchAudioFolders(candidates, query, slot, candidates.length);
        const selected = layers.find(layer => ranked.some(item => item.assetId === layer.arquivo));
        const candidate = selected?.arquivo ?? ranked[0]?.assetId;
        if (candidate) {
          next = swapEnvironmentAsset(next, slot, candidate, files);
          used.add(candidate);
        } else if (eligible || surface) {
          next = setSlot(next, slot, "");
        }
      }
    }
    if (eligible && next.selected_assets?.rare_events) {
      next = { ...next, selected_assets: { ...next.selected_assets,
        rare_events: next.selected_assets.rare_events.filter(event => eligible.has(event.file)),
      } };
    }
    for (let i = 0; !layerMap?.curvas_chuva && i < next.automation_keyframes.length; i++) {
      const current = next.automation_keyframes[i];
      const reply = localReply(narrative, current, next.selected_assets?.rare_events?.[0]?.max_occurrences ?? 0);
      if (reply) {
        // Os eventos são globais. Uma única decisão evita multiplicá-los pelos atos.
        if (i > 0) delete reply.patch.thunder;
        next = applyDirection(next, i, reply.patch) ?? next;
      }
    }
    const result = onChange(next, { soundNarrative: narrative, sourceImagePath: image?.path });
    appliedVisual.current = true;
    setError(result.blocked.length ? "Controles protegidos: " + result.blocked.map(path => protectable[path as LockPath] ?? path).join(", ") : "");
    return result;
  }

  return <aside className="rain-director" aria-label="Diretor de som">
    <div className="rain-panel-head"><h3>Diretor de som</h3><button type="button" onClick={onUndo} disabled={!canUndo || locked}>Desfazer</button></div>
    <div className="rain-director-status">
      {(tab === "chat" && modelMode === "local") || !configured.available || configured.mcp ?
        <button type="button" onClick={() => openSettings(true, "models")}>{tab === "image" ? "Escolher IA com visão" : configured.mcp ? "MCP externo · modo local" : "Motor local · escolher IA"}</button> :
        <StudioAiStatus compact role={tab === "image" ? "descritor_imagem" : "chat"} />}
      <button type="button" onClick={onBrief}>Sensações e pedido</button>
    </div>
    <div className="rain-segments">
      <button type="button" disabled={locked} aria-pressed={tab === "image"} onClick={() => setTab("image")}>Designer Visual</button>
      <button type="button" disabled={locked} aria-pressed={tab === "chat"} onClick={() => setTab("chat")}>Chat Diretor</button>
    </div>
    {(composition || startingComposition) ? <DirectorStage title={projectName||title} waiting={composition?.waitingForMcp} local={()=>void useInternalEngine()}/> : tab === "chat" ? <>
      {busy && <StudioWorkStatus title="Editando o ato" detail="Aplicando seu pedido à cena." />}
      <div className="rain-chat" aria-live="polite">{chat.length ? chat.map((item, i) => <p key={i}><strong>{item.from}</strong><span>{item.body}</span></p>) : <p>Descreva o ajuste que quer ouvir no ato selecionado.</p>}</div>
      <div className="rain-chat-quick">{["Mais trovoadas", "Chuva mais abafada", "Garoa para dormir"].map(prompt => <button key={prompt} type="button" disabled={busy} onClick={() => void send(prompt)}>{prompt}</button>)}</div>
      {project.meta.extraNotes?.trim() && <button type="button" className="rain-use-brief" disabled={busy} onClick={() => setText(project.meta.extraNotes ?? "")}>Usar pedido da cena</button>}
      <form className="rain-chat-input" onSubmit={event => { event.preventDefault(); void send(text); }}>
        <input maxLength={600} value={text} placeholder="O que muda neste ato?" aria-label="Comando ao Diretor" onChange={event => setText(event.target.value)} />
        <button className="rain-primary" disabled={busy || !text.trim()}>Enviar</button>
      </form>
      <label className="rain-director-mode">Processamento <select value={modelMode} onChange={event => setModelMode(event.target.value as "local" | "configured")}><option value="local">Local</option><option value="configured">IA dos Ajustes</option></select></label>
    </> : <>
      <button type="button" disabled={locked}
        className={"rain-image-drop" + (image ? " rain-image-filled" : "") + (dragOver ? " rain-image-over" : "") + (busy ? " rain-image-scanning" : "")}
        aria-label={image ? "Trocar imagem da cena" : "Escolher imagem da cena"}
        onClick={async () => {
          try {
            const file = await open({ multiple: false, filters: [{ name: "Imagem", extensions: ["png", "jpg", "jpeg", "webp"] }] });
            if (typeof file === "string") loadImage(file);
          } catch (cause) { setError(String(cause)); }
        }}>
        {image ? <>
          <img src={image.preview} alt="Imagem de referência da cena" />
          {!busy && <span className="rain-image-swap">Trocar imagem</span>}
        </> : <>
          <i className="rain-image-orb"><svg viewBox="0 0 32 32" aria-hidden="true"><rect x="4" y="6" width="24" height="20" rx="3.5" /><circle cx="11.5" cy="13" r="2.4" /><path d="M5 23l7-7 5 5 3.5-3.5L27 24" /></svg></i>
          <strong>Solte a imagem da cena aqui</strong>
          <span>PNG, JPEG ou WebP · título e narrativa automáticos</span>
          <em className="rain-image-pick">Escolher imagem</em>
        </>}
      </button>
      {busy ? <ol className="rain-steps" aria-live="polite">
        <li data-state="done">Imagem recebida</li>
        <li data-state={quickPreview ? "done" : "active"}>Título e narrativa <small>{quickPreview ? "pronto" : <Elapsed hint="estimativa" estimate={estimate} />}</small></li>
        <li data-state={quickPreview ? "active" : "wait"}>Mapa de camadas <small>{quickPreview ? <Elapsed hint="cerca de 1,5 min" /> : "cerca de 1,5 min"}</small></li>
      </ol> : image && <button type="button" className="rain-reanalyze" disabled={locked} onClick={() => void analyze(image.path)}>Reanalisar imagem</button>}
      {image&&<div className="scene-actions"><span className="scene-status" role="status">{status}{!busy&&signature!==analyzedPriorities.current?' · Reanalise para atualizar as escolhas.':''}</span>
      <button type="button" onClick={()=>{analysisRun.current++;setBusy(false);setImage(undefined);setLayerMap(undefined);setActPlan(undefined);setQuickPreview(false);setTitle('');setNarrative('');report('');setError('');onChange(scene,{sourceImagePath:undefined,soundNarrative:''})}}>Remover imagem</button></div>}
      <RainPriorities files={files} value={priorities} disabled={locked} onChange={setPriorities}
        stale={!!layerMap && analyzedPriorities.current !== "" && analyzedPriorities.current !== signature} />
      <label className="rain-title-field"><span>Título do vídeo <small>{Array.from(title).length}/100</small></span>
        <textarea disabled={locked} rows={3} value={title} placeholder="O título aparece aqui logo depois da imagem."
          onChange={event => setTitle(Array.from(event.target.value.replace(/\n/g, " ")).slice(0, 100).join(""))} /></label>
      <label>Narrativa sonora<textarea placeholder="Descreva onde o ouvinte está, o que se ouve e como a chuva evolui." disabled={locked} rows={3} value={narrative} onChange={event => setNarrative(event.target.value)} /></label>
      {layerMap && <details><summary>Mapa de camadas</summary><textarea aria-label="Mapa de camadas em JSON" rows={8} readOnly value={JSON.stringify(layerMap, null, 2)} /></details>}
      <div className="rain-chat-quick">
        <button type="button" disabled={!title} onClick={() => void navigator.clipboard.writeText(title)}>Copiar título</button>
        <button type="button" disabled={locked || (!title && !narrative)} onClick={() => void applyCurrentVisual()}>Aplicar à cena</button>
      </div>
      <div className="rain-generate">
        <button type="button" className="rain-primary" disabled={locked || !(title.trim()||projectName) || !hasCatalog} onClick={() => void generateAudio()}>
          Gerar áudio
        </button>
        {onCancel && <button type="button" className="np-cancel" onClick={onCancel}>Cancelar</button>}
        <p>{hasCatalog ? "As faixas poderão ser editadas depois." : "Configure e indexe o acervo para gerar áudio."}</p>
      </div>
    </>}
    {(error || compositionError) && <p role="alert">{error || compositionError}</p>}
  </aside>;
}

/** Tempo decorrido da etapa em andamento, ao lado da estimativa. */
function Elapsed({ hint,estimate }: { hint: string;estimate?:number }) {
  const [seconds, setSeconds] = useState(0);
  useEffect(() => { const id = window.setInterval(() => setSeconds(value => value + 1), 1000); return () => window.clearInterval(id); }, []);
  return <span className="rain-elapsed"><b>{Math.floor(seconds / 60)}:{String(seconds % 60).padStart(2, "0")}</b> · {estimate?(seconds<estimate?"≈ "+(estimate-seconds)+" s restantes":"ainda analisando…"):hint}</span>;
}
