import { useEffect, useMemo, useRef, useState, type CSSProperties, type KeyboardEvent } from "react";
import { open as openDialog } from "@tauri-apps/plugin-dialog";
import { FileMenu } from "./FileMenu";
import { invoke } from "@tauri-apps/api/core";
import { api, isTauri } from "../../ipc/api";
import { useStudio } from "../../stores/studioStore";
import { StudioAiStatus } from "../intake/StudioAiStatus";
import { projectsChanged, type SavedRainProject } from "../intake/StudioLibrary";
import { Icon } from "../apple/Icon";
import type { ProjectInfo } from "../../ipc/types";
import { version } from "../../../package.json";
import "./home.css";

type Theme = "system" | "light" | "dark";
type Sort = "name" | "recent" | "duration";
type Listing = { project_id: string; has_audio: boolean; size_bytes: number; modified_ms: number };
type Row = {
  key: string; title: string; duration: number; generated: boolean; time: number; size?: number;
  image?: string | null; open: () => Promise<void> | void;
};

/** Animações: "on" (padrão, pedido do usuário) anima mesmo com os efeitos do Windows desligados; "system" segue o Windows. */
export type MotionPref = "on" | "system";
export const readMotion = (): MotionPref => localStorage.getItem("pluvora-motion") === "system" ? "system" : "on";
export function reduceMotion() {
  return readMotion() === "system" && matchMedia("(prefers-reduced-motion: reduce)").matches;
}
export function applyMotion() { document.documentElement.classList.toggle("lg-reduce-motion", reduceMotion()); }
applyMotion();

/** Brilho de baixo segue o mouse (20%–80%), suavizado por quadro; toque e "reduzir movimento" ficam de fora. */
export function usePointerGlow<T extends HTMLElement>() {
  const ref = useRef<T>(null);
  useEffect(() => {
    const element = ref.current;
    if (!element || !matchMedia("(hover: hover) and (pointer: fine)").matches || reduceMotion()) return;
    let target = 50, current = 50, frame = 0;
    const step = () => {
      current += (target - current) * 0.16;
      element.style.setProperty("--glow-x", current.toFixed(1) + "%");
      frame = Math.abs(target - current) > 0.1 ? requestAnimationFrame(step) : 0;
    };
    const kick = () => { if (!frame) frame = requestAnimationFrame(step); };
    const move = (event: PointerEvent) => {
      if (event.pointerType !== "mouse") return;
      const box = element.getBoundingClientRect();
      target = 20 + 60 * Math.min(1, Math.max(0, (event.clientX - box.left) / box.width));
      kick();
    };
    const leave = () => { target = 50; kick(); };
    element.addEventListener("pointermove", move);
    element.addEventListener("pointerleave", leave);
    return () => { cancelAnimationFrame(frame); element.removeEventListener("pointermove", move); element.removeEventListener("pointerleave", leave); };
  }, []);
  return ref;
}

export function readTheme(): Theme {
  const stored = localStorage.getItem("audion-rain-theme");
  return stored === "light" || stored === "dark" ? stored : "system";
}

/** Miniatura pequena (JPEG ~320 px) guardada por caminho: a lista não decodifica a imagem grande de novo. */
const thumbs = new Map<string, Promise<string>>();
function thumbnail(path: string) {
  const cached = localStorage.getItem("pluvora-thumb:" + path);
  if (cached) return Promise.resolve(cached);
  let job = thumbs.get(path);
  if (!job) {
    job = api.loadImagePreview(path).then(async source => {
      // A CSP não libera fetch de data: (connect-src); <img> pode (img-src data:).
      const bitmap = new Image();
      bitmap.src = source;
      await bitmap.decode();
      const scale = 320 / Math.max(bitmap.naturalWidth, bitmap.naturalHeight);
      const canvas = document.createElement("canvas");
      canvas.width = Math.round(bitmap.naturalWidth * scale);
      canvas.height = Math.round(bitmap.naturalHeight * scale);
      canvas.getContext("2d")!.drawImage(bitmap, 0, 0, canvas.width, canvas.height);
      const small = canvas.toDataURL("image/jpeg", 0.82);
      try { localStorage.setItem("pluvora-thumb:" + path, small); } catch { /* cota cheia: fica só na memória */ }
      return small;
    });
    thumbs.set(path, job);
  }
  return job;
}

function Thumb({ path }: { path?: string | null }) {
  const [src, setSrc] = useState<string>();
  useEffect(() => {
    let alive = true;
    if (path) void thumbnail(path).then(value => { if (alive) setSrc(value); }).catch(() => {});
    return () => { alive = false; };
  }, [path]);
  return <span className="home-thumb" data-loaded={!!src}>
    {src ? <img src={src} alt="" decoding="async" /> : <Icon name="drop" size={26} />}
  </span>;
}

const clock = (seconds: number) => {
  const s = Math.round(seconds);
  return [Math.floor(s / 3600), Math.floor(s / 60) % 60, s % 60].map(n => String(n).padStart(2, "0")).join(":");
};
const bytes = (value: number) => value >= 1e9 ? (value / 1e9).toFixed(2).replace(".", ",") + " GB"
  : value >= 1e6 ? Math.round(value / 1e6) + " MB" : Math.max(1, Math.round(value / 1e3)) + " KB";
function ago(ms: number, now: number) {
  const s = Math.max(0, Math.round((now - ms) / 1000));
  if (s < 60) return "há " + s + (s === 1 ? " segundo" : " segundos");
  const m = Math.round(s / 60);
  if (m < 60) return "há " + m + (m === 1 ? " minuto" : " minutos");
  const h = Math.round(m / 60);
  if (h < 24) return "há " + h + (h === 1 ? " hora" : " horas");
  const d = Math.round(h / 24);
  return d === 1 ? "ontem" : "há " + d + " dias";
}

function MotionPill() {
  const [motion, setMotion] = useState<MotionPref>(readMotion);
  return <label className="home-pill home-theme" title="Os efeitos de animação do Windows estão desligados neste PC? Em Ligadas, o Bruma anima mesmo assim.">
    <Icon name="pulse" size={15} />
    <select aria-label="Animações" value={motion} onChange={event => {
      const next = event.target.value as MotionPref;
      setMotion(next); localStorage.setItem("pluvora-motion", next); applyMotion();
    }}>
      <option value="on">Animações</option><option value="system">Seguir o Windows</option>
    </select>
  </label>;
}

export function BrumaTopBar({ theme, onTheme, onClassic, onHome }: {
  theme: Theme; onTheme: (theme: Theme) => void; onClassic: () => void; onHome?: () => void;
}) {
  return <header className="home-topbar">
    <FileMenu />
    <button type="button" className="home-brand" onClick={onHome} aria-label="Bruma Studio — Início">
      <img src="/bruma.png" alt="" /><span>Bruma Studio</span><small>v{version}</small>
    </button>
    <div className="home-top-actions">
      <StudioAiStatus />
      <button type="button" className="home-pill" disabled title="Abra um projeto para proteger controles da IA"><Icon name="shield" size={15} />Proteções</button>
      <label className="home-pill home-theme"><Icon name="moon" size={15} />
        <select aria-label="Tema" value={theme} onChange={event => onTheme(event.target.value as Theme)}>
          <option value="system">Sistema</option><option value="dark">Escuro</option><option value="light">Claro</option>
        </select>
      </label>
      <MotionPill />
      <button type="button" className="home-pill home-ghost" onClick={onClassic}>Criação clássica</button>
    </div>
  </header>;
}

type Cache = { projects: ProjectInfo[]; saved: SavedRainProject[]; stats: Record<string, Listing> };
const cacheKey = "pluvora-recentes";
function readCache(): Cache {
  try { return { projects: [], saved: [], stats: {}, ...JSON.parse(localStorage.getItem(cacheKey) ?? "{}") }; }
  catch { return { projects: [], saved: [], stats: {} }; }
}

export function HomeScreen({ onNew, onClassic, onOpenRain, onAmbientStudio, backdrop = false }: {
  onNew: () => void; onClassic: () => void; onOpenRain: (id: string) => void;
  onAmbientStudio?: () => void;
  /** Atrás do pop-up Novo projeto: só visual, sem foco nem clique. */
  backdrop?: boolean;
}) {
  const [cache] = useState(readCache);
  const live = useStudio(state => state.recentProjects);
  const loaded = useStudio(state => state.settings !== null);
  const openAmbient = useStudio(state => state.openAmbientStudio);
  // Lista guardada aparece na hora; a do disco substitui quando chega.
  const projects = loaded || live.length ? live : cache.projects;
  const openLegacy = useStudio(state => state.openProjectBySlug);
  const [theme, setTheme] = useState<Theme>(readTheme);
  const [saved, setSaved] = useState<SavedRainProject[]>(cache.saved);
  const [stats, setStats] = useState<Record<string, Listing>>(cache.stats);
  const [filter, setFilter] = useState("");
  const [sort, setSort] = useState<Sort>("recent");
  const [opening, setOpening] = useState<string>();
  const [error, setError] = useState("");
  const now = useMemo(() => Date.now(), [projects, saved, stats]);
  const list = useRef<HTMLDivElement>(null);
  const card = usePointerGlow<HTMLDivElement>();

  useEffect(() => {
    if (!isTauri()) return;
    let alive = true;
    const load = () => {
      void invoke<SavedRainProject[]>("list_rain_workspaces").then(items => { if (alive) setSaved(items); }).catch(() => {});
      void invoke<Listing[]>("project_listing_stats").then(items => {
        if (alive) setStats(Object.fromEntries(items.map(item => [item.project_id, item])));
      }).catch(() => {});
    };
    load();
    window.addEventListener(projectsChanged, load);
    return () => { alive = false; window.removeEventListener(projectsChanged, load); };
  }, [projects]);

  useEffect(() => {
    if (!loaded) return;
    try { localStorage.setItem(cacheKey, JSON.stringify({ projects: live.map(({ scene_plan: _plan, description: _text, ...info }) => info), saved, stats })); }
    catch { /* cota cheia: segue sem cache */ }
  }, [loaded, live, saved, stats]);

  const rows = useMemo(() => {
    // Variações do mesmo vídeo: só a mais nova aparece.
    const latest = new Map<string, (typeof projects)[number]>();
    for (const item of projects) {
      const group = item.variation_group ?? item.project_id;
      const existing = latest.get(group);
      if (!existing || (existing.variation_number ?? 1) < (item.variation_number ?? 1)) latest.set(group, item);
    }
    const all: Row[] = [
      ...Array.from(latest.values(), info => {
        const stat = stats[info.project_id];
        return {
          key: "mix-" + info.project_id, title: info.title, duration: info.duration_sec, generated: stat?.has_audio ?? true,
          time: stat?.modified_ms || Date.parse(info.created_at) || 0, size: stat?.size_bytes, image: info.image_path,
          open: () => openLegacy(info.slug),
        };
      }),
      ...saved.map(item => ({
        key: "rain-" + item.id, title: item.title, duration: item.durationSeconds, generated: false,
        time: item.modifiedMs, open: () => onOpenRain(item.id),
      })),
    ];
    const needle = filter.trim().toLocaleLowerCase("pt-BR");
    return all.filter(row => !needle || row.title.toLocaleLowerCase("pt-BR").includes(needle)).sort((a, b) =>
      sort === "name" ? a.title.localeCompare(b.title, "pt-BR") : sort === "duration" ? b.duration - a.duration : b.time - a.time);
  }, [projects, saved, stats, filter, sort, openLegacy, onOpenRain]);

  async function open(row: Row) {
    if (opening) return;
    setOpening(row.key);
    setError("");
    try { await row.open(); }
    catch (cause) { setError(String(cause)); }
    finally { setOpening(undefined); }
  }
  async function browse() {
    setError("");
    try {
      const base = projects[0]?.bundle_path.replace(/[\\/][^\\/]+[\\/]?$/, "");
      const folder = await openDialog({ directory: true, multiple: false, defaultPath: base, title: "Abrir projeto do Bruma" });
      if (typeof folder !== "string") return;
      const slug = folder.replace(/[\\/]+$/, "").split(/[\\/]/).at(-1) ?? "";
      await open({ key: "pasta", title: slug, duration: 0, generated: true, time: 0, open: () => openLegacy(slug) });
    } catch (cause) { setError(String(cause)); }
  }
  function changeTheme(next: Theme) { setTheme(next); localStorage.setItem("audion-rain-theme", next); }
  function moveFocus(event: KeyboardEvent<HTMLDivElement>) {
    if (event.key !== "ArrowDown" && event.key !== "ArrowUp") return;
    const items = [...(list.current?.querySelectorAll<HTMLButtonElement>(".home-row") ?? [])];
    const at = items.indexOf(document.activeElement as HTMLButtonElement);
    items[Math.max(0, Math.min(items.length - 1, at + (event.key === "ArrowDown" ? 1 : -1)))]?.focus();
    event.preventDefault();
  }

  return <main className={"home home-theme-" + theme + (backdrop ? " is-backdrop" : "")} inert={backdrop} aria-hidden={backdrop || undefined}>
    <BrumaTopBar theme={theme} onTheme={changeTheme} onClassic={onClassic} />
    <div className="home-body">
      <nav className="home-side" aria-label="Navegação">
        <button type="button" className="home-new" onClick={onNew}><span aria-hidden="true">+</span>Novo projeto</button>
        <button type="button" className="home-open" onClick={() => void browse()}>Abrir projeto</button>
        <button type="button" className="home-ambient" onClick={() => (onAmbientStudio ? onAmbientStudio() : openAmbient())}>
          <span className="home-ambient-dot" aria-hidden="true" />
          Ambient Studio
        </button>
        <hr />
        <a className="home-nav-item" aria-current="page">Início</a>
      </nav>
      <section className="home-main">
        <h1>Boas-vindas ao Bruma Studio</h1>
        <div className="home-card" ref={card}>
          <i className="lg-bloom" aria-hidden="true" />
          <div className="home-card-head">
            <h2>Recente</h2>
            <label className="home-search">
              <svg viewBox="0 0 24 24" aria-hidden="true"><circle cx="11" cy="11" r="6.5" /><path d="M16 16l4.5 4.5" /></svg>
              <input type="search" placeholder="Filtrar projetos recentes" aria-label="Filtrar projetos recentes"
                value={filter} onChange={event => setFilter(event.target.value)} />
            </label>
            <div className="home-sort" role="radiogroup" aria-label="Ordenar por" data-sort={sort}>
              <i aria-hidden="true" />
              {(["name", "recent", "duration"] as const).map(value => <button key={value} type="button" role="radio" aria-checked={sort === value}
                onClick={() => setSort(value)}>{{ name: "Nome", recent: "Recente", duration: "Duração" }[value]}</button>)}
            </div>
          </div>
          <div className="home-rows" ref={list} onKeyDown={moveFocus}>
            {rows.map((row, i) => <button key={row.key} type="button" className="home-row" style={{ "--i": Math.min(i, 8) } as CSSProperties}
              aria-busy={opening === row.key} disabled={!!opening && opening !== row.key} onClick={() => void open(row)}>
              <Thumb path={row.image} />
              <strong title={row.title}>{row.title}</strong>
              <span className="home-num">{row.generated ? clock(row.duration) : "—"}</span>
              <span className={"home-badge" + (row.generated ? " is-generated" : "")}>{opening === row.key ? "Abrindo…" : row.generated ? "Gerado" : "Rascunho"}</span>
              <span>{ago(row.time, now)}</span>
              <span className="home-num">{row.size ? bytes(row.size) : "—"}</span>
            </button>)}
            {!rows.length && <div className="home-empty">
              {filter ? <p>Nenhum projeto com “{filter}”.</p> : <>
                <Icon name="drop" size={30} />
                <p>Crie seu primeiro áudio de chuva</p>
                <button type="button" className="home-new" onClick={onNew}><span aria-hidden="true">+</span>Novo projeto</button>
              </>}
            </div>}
          </div>
          {error && <p className="home-error" role="alert">Falha ao abrir o projeto. {error}</p>}
        </div>
      </section>
    </div>
  </main>;
}
