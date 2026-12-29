import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { open } from "@tauri-apps/plugin-dialog";
import { isTauri } from "../../ipc/api";
import { useStudio } from "../../stores/studioStore";
import { plural } from "../../text";
import { ScanStatus } from "../ScanStatus";
import { SENSATIONS } from "./sensations";

export type SavedRainProject = { id: string; title: string; durationSeconds: number; modifiedMs: number };
export const projectsChanged = "audion-rain-projects";

export function StudioVaultPanel({searchable=false}:{searchable?:boolean}={}) {
  const [filter,setFilter]=useState<string>()
  const normalize=(s:string)=>s.toLowerCase().normalize("NFD").replace(/[\u0300-\u036f]/g,"")
  const { settings, categories, scanning, scanProgress, refreshVault, setVaultRoots, setSettingsOpen } = useStudio();
  const shown=filter?categories.filter(c=>normalize(c.category).includes(normalize(filter.trim()))):categories
  const [error, setError] = useState("");
  const indexed = categories.reduce((total, category) => total + category.count, 0);
  const root = settings?.vault_roots[0];
  async function changeFolder() {
    setError("");
    try {
      const selected = await open({ directory: true, multiple: false, defaultPath: root });
      if (typeof selected === "string") await setVaultRoots([selected, ...(settings?.vault_roots.slice(1).filter(folder => folder !== selected) ?? [])]);
    } catch (error) { setError(String(error)); }
  }
  return <section className="rain-home-card" aria-label="Acervo">
    <div className="rain-panel-head"><h3>Acervo</h3><span>Somente leitura</span></div>
    <p className="rain-vault-path" title={root}>{root || "Nenhuma pasta selecionada"}</p>
    {scanProgress ? <ScanStatus /> : <p>{plural(indexed, "gravação", "gravações")} · {plural(categories.length, "categoria", "categorias")}</p>}
    <div className="rain-home-actions">
      <button type="button" disabled={scanning} onClick={() => void changeFolder()}>Alterar pasta</button>
      <button type="button" disabled={scanning || !root} onClick={() => {
        setError(""); void refreshVault().catch(error => setError(String(error)));
      }}>{scanning ? "Indexando…" : "Reindexar"}</button>
      <button type="button" onClick={() => setSettingsOpen(true, "library")}>Ajustes do acervo</button>
      {searchable&&<button type="button" className="vault-search" aria-label="Buscar categorias" aria-expanded={filter!==undefined}
        onClick={()=>setFilter(filter===undefined?'':undefined)}>
        <svg width="15" height="15" viewBox="0 0 20 20" fill="none" stroke="currentColor" strokeWidth="1.6" aria-hidden><circle cx="8" cy="8" r="5.5"/><path d="m12 12 5 5"/></svg>
      </button>}
    </div>
    {error && <p role="alert">{error}</p>}
    {filter!==undefined&&<input className="np-input" type="search" autoFocus placeholder="Buscar categoria" aria-label="Buscar categoria" value={filter} onChange={e=>setFilter(e.target.value)} onKeyDown={e=>{if(e.key==='Escape'){e.stopPropagation();setFilter(undefined)}}}/>}
    {filter&&!shown.length&&<p role="status">Nenhuma categoria encontrada.</p>}
    <div className="rain-vault-cats" aria-label="Categorias do acervo">
      {shown.map(category => <span key={category.category}>{category.category} <b>{category.count}</b></span>)}
    </div>
  </section>;
}


function formatDuration(seconds: number) {
  const hours = Math.floor(seconds / 3600);
  const minutes = Math.floor(seconds % 3600 / 60);
  if (!hours) return minutes + " min";
  return hours + "h" + (minutes ? " " + minutes + " min" : "");
}

export function StudioRecents({ onOpenRain, onOpenLegacy, rain = false }: {
  onOpenRain: (id: string) => void | Promise<void>; onOpenLegacy: (slug: string) => Promise<void>; rain?: boolean;
}) {
  const projects = useStudio(state => state.recentProjects);
  const [saved, setSaved] = useState<SavedRainProject[]>([]);
  const [opening, setOpening] = useState<string>();
  const [error, setError] = useState("");

  async function openProject(key: string, action: () => void | Promise<void>) {
    if (opening) return;
    setOpening(key);
    setError("");
    try { await action(); }
    catch (cause) { setError(String(cause)); }
    finally { setOpening(undefined); }
  }
  useEffect(() => {
    if (!isTauri()) return;
    let active = true;
    const load = () => void invoke<SavedRainProject[]>("list_rain_workspaces")
      .then(result => { if (active) setSaved(result); }).catch(() => {});
    load();
    window.addEventListener(projectsChanged, load);
    return () => { active = false; window.removeEventListener(projectsChanged, load); };
  }, []);
  const latestMixes = new Map<string, (typeof projects)[number]>();
  for (const item of projects) {
    const group = item.variation_group ?? item.project_id;
    const existing = latestMixes.get(group);
    if (!existing || (existing.variation_number ?? 1) < (item.variation_number ?? 1)) latestMixes.set(group, item);
  }
  const display = [
    ...Array.from(latestMixes.values(), project => ({
      key: "mix-" + project.project_id, title: project.title, duration: project.duration_sec,
      time: Date.parse(project.created_at) || 0, sensation: SENSATIONS.find(item => item.id === (project.sensation ?? project.style_preset)),
      click: () => onOpenLegacy(project.slug),
    })),
    ...saved.map(project => ({
      key: "rain-" + project.id, title: project.title, duration: project.durationSeconds,
      time: project.modifiedMs, sensation: undefined, click: () => onOpenRain(project.id),
    })),
  ].sort((left, right) => right.time - left.time).slice(0, 8);

  return <section className={"recent-strip" + (rain ? " rain-home-card rain-recent" : "")} aria-label="Projetos recentes">
    <h3 className="section-title">Projetos recentes</h3>
    <div className="recent-list">
      {display.map(project => <button key={project.key} type="button" className="recent-card" disabled={!!opening} onClick={() => void openProject(project.key, project.click)}>
        <span className="recent-title">{project.title}</span>
        <span className="recent-meta">{project.sensation && <i className="sens-dot" style={{ backgroundColor: project.sensation.color }} />}{project.sensation?.label ?? (project.key.startsWith("rain-") ? "Cena de chuva" : "Projeto de áudio")} · {formatDuration(project.duration)}</span>
      </button>)}
    </div>
    {opening && <p role="status">Abrindo projeto…</p>}
    {error && <p role="alert">Falha ao abrir projeto. {error}</p>}
    {!display.length && <p className="field-hint">Seus projetos salvos aparecem aqui.</p>}
  </section>;
}
