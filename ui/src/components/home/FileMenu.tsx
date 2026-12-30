import { useEffect, useRef, useState } from "react";
import { isTauri } from "@tauri-apps/api/core";
import { invoke } from "../../ipc/invoke";
import { listen } from "@tauri-apps/api/event";
import { open as openDialog, save as saveDialog } from "@tauri-apps/plugin-dialog";
import { useStudio } from "../../stores/studioStore";
import "./fileMenu.css";

/** Pede ao App o pop-up Novo projeto (com imagem). */
export const fileNewEvent = "pluvora:file-new";
// Só um menu montado responde aos atalhos (Início atrás do pop-up + editor).
const owners: symbol[] = [];

type Progress = { stage: string; percent: number; eta_sec: number; message: string };

/** Menu "Arquivo" como no Audition: Novo, Abrir, Abrir recente, Salvar e Salvar como (.sesx). */
export function FileMenu() {
  const [open, setOpen] = useState<{ left: number; top: number } | false>(false);
  const [recentOpen, setRecentOpen] = useState(false);
  const [status, setStatus] = useState<{ text: string; percent?: number; error?: boolean; busy?: boolean } | null>(null);
  const root = useRef<HTMLDivElement>(null);
  const project = useStudio(state => state.project);
  const recent = useStudio(state => state.recentProjects);
  const openBySlug = useStudio(state => state.openProjectBySlug);
  const commitEdl = useStudio(state => state.commitEdl);
  const edl = project?.edl;

  useEffect(() => {
    if (!open) return;
    const close = (event: PointerEvent) => { if (!root.current?.contains(event.target as Node)) setOpen(false); };
    const esc = (event: KeyboardEvent) => { if (event.key === "Escape") setOpen(false); };
    window.addEventListener("pointerdown", close);
    window.addEventListener("keydown", esc);
    return () => { window.removeEventListener("pointerdown", close); window.removeEventListener("keydown", esc); };
  }, [open]);

  useEffect(() => {
    if (!isTauri()) return;
    const offs = [
      listen<Progress>("sesx-progress", ({ payload }) => setStatus({ text: payload.message, percent: payload.percent,
        error: payload.stage === "error", busy: payload.stage !== "error" && payload.stage !== "done" })),
      listen<string>("sesx-done", ({ payload }) => setStatus({ text: `Sessão do Audition salva em ${payload}` })),
    ];
    return () => { offs.forEach(off => void off.then(fn => fn())); };
  }, []);

  // Atalhos do Audition: Ctrl+S salva, Ctrl+Shift+S salva como, Ctrl+O abre, Ctrl+N novo.
  const me = useRef(Symbol("menu")).current;
  useEffect(() => { owners.push(me); return () => { owners.splice(owners.indexOf(me), 1); }; }, [me]);
  useEffect(() => {
    const keys = (event: KeyboardEvent) => {
      if (owners.at(-1) !== me || event.defaultPrevented) return;
      if (!(event.ctrlKey || event.metaKey) || event.altKey || event.repeat) return;
      const key = event.key.toLowerCase();
      if (key !== "s" && (event.shiftKey || (key !== "o" && key !== "n"))) return;
      event.preventDefault();
      const state = useStudio.getState();
      // O menu permanece montado atrás dos diálogos e da fila.
      if (state.settingsOpen || state.exportOpen || state.variationBusy || state.timelineComposition ||
          root.current?.closest("[inert]") || document.querySelector('.encoder,dialog[open],.compose-page,[aria-modal="true"]')) return;
      if (key === "s") {
        if (!status?.busy) run(event.shiftKey ? () => saveAs() : saveNow);
      } else if (key === "o") run(browse);
      else run(() => window.dispatchEvent(new Event(fileNewEvent)));
    };
    window.addEventListener("keydown", keys);
    return () => window.removeEventListener("keydown", keys);
  });

  function run(action: () => unknown) { setOpen(false); setRecentOpen(false); void Promise.resolve(action()).catch(cause => setStatus({ text: String(cause), error: true })); }

  async function browse() {
    const base = recent[0]?.bundle_path.replace(/[\\/][^\\/]+[\\/]?$/, "");
    const folder = await openDialog({ directory: true, multiple: false, defaultPath: base, title: "Abrir projeto do Bruma" });
    if (typeof folder !== "string") return;
    await openBySlug(folder.replace(/[\\/]+$/, "").split(/[\\/]/).at(-1) ?? "");
  }

  async function saveNow() {
    if (!edl) return;
    await commitEdl(edl);
    setStatus({ text: "Projeto salvo." });
    window.setTimeout(() => setStatus(old => old?.text === "Projeto salvo." ? null : old), 2500);
  }

  async function saveAs(light = false) {
    if (!edl || !project) return;
    const name = project.info.title.replace(/[<>:"/\\|?*]/g, "_").slice(0, 80).trim() || "Sessão Bruma";
    const picked = await saveDialog({
      title: light ? "Salvar sessão leve do Adobe Audition" : "Salvar como sessão do Adobe Audition",
      defaultPath: `${name}${light ? " - leve" : ""}.sesx`,
      filters: [{ name: "Sessão do Adobe Audition (*.sesx)", extensions: ["sesx"] }],
    });
    if (!picked) return;
    // A sessão vai numa pasta própria, com os áudios em "Audio" ao lado do .sesx.
    const file = picked.toLowerCase().endsWith(".sesx") ? picked : `${picked}.sesx`;
    const base = file.split(/[\\/]/).at(-1)!.replace(/\.sesx$/i, "");
    const dir = file.slice(0, file.length - base.length - 5);
    const target = `${dir}${base}\\${base}.sesx`;
    setStatus({ text: "Preparando a sessão do Audition…", percent: 0, busy: true });
    await invoke("export_audition_session", { outFile: target, light });
  }

  return <div className="file-menu" ref={root}>
    <button type="button" className={"file-menu-trigger" + (open ? " is-open" : "")} aria-haspopup="menu" aria-expanded={!!open}
      onClick={event => { const r = event.currentTarget.getBoundingClientRect(); setOpen(value => value ? false : { left: r.left, top: r.bottom + 4 }); setRecentOpen(false); }}>Arquivo</button>
    {open && <div className="file-menu-pop file-menu-main" role="menu" style={open}>
      <button type="button" role="menuitem" onClick={() => run(() => window.dispatchEvent(new Event(fileNewEvent)))}><span>Novo</span><kbd>Ctrl+N</kbd></button>
      <button type="button" role="menuitem" onClick={() => run(browse)}><span>Abrir…</span><kbd>Ctrl+O</kbd></button>
      <div className="file-menu-sub" onPointerEnter={() => setRecentOpen(true)} onPointerLeave={() => setRecentOpen(false)}>
        <button type="button" role="menuitem" aria-haspopup="menu" aria-expanded={recentOpen} disabled={!recent.length}
          onClick={() => setRecentOpen(value => !value)}><span>Abrir recente</span><span aria-hidden="true">›</span></button>
        {recentOpen && recent.length > 0 && <div className="file-menu-pop file-menu-recent" role="menu">
          {recent.slice(0, 12).map(item => <button key={item.project_id} type="button" role="menuitem" title={item.title}
            onClick={() => run(() => openBySlug(item.slug))}><span>{item.title}</span></button>)}
        </div>}
      </div>
      <hr />
      <button type="button" role="menuitem" disabled={!edl} onClick={()=>run(async()=>{
        const path=await saveDialog({defaultPath:'Bruma-snapshot.json',filters:[{name:'Timeline JSON',extensions:['json']}]})
        if(path)await invoke('session_snapshot',{path})
      })}>Salvar snapshot (.json)…</button>
      <button type="button" role="menuitem" disabled={!edl} onClick={() => run(saveNow)}><span>Salvar</span><kbd>Ctrl+S</kbd></button>
      <button type="button" role="menuitem" disabled={!edl || status?.busy} onClick={() => run(() => saveAs())}
        title="Uma faixa por camada, com o som e os efeitos do Bruma já gravados. Ocupa cerca de 1 GB por hora em cada camada."><span>Sessão do Audition (.sesx)…</span><kbd>Ctrl+Shift+S</kbd></button>
      <button type="button" role="menuitem" disabled={!edl || status?.busy} onClick={() => run(() => saveAs(true))}
        title="Cada corte e emenda editável no Audition. Rápida e pequena, mas sem os efeitos do Bruma. Projetos de várias horas têm milhares de clipes e demoram a abrir no Audition."><span>Sessão leve do Audition (.sesx)…</span></button>
    </div>}
    {status && <div className={"file-menu-status" + (status.error ? " is-error" : "")} role="status">
      <span>{status.text}</span>
      {status.busy && status.percent !== undefined && <progress max={100} value={status.percent} />}
      {status.busy
        ? <button type="button" onClick={() => void invoke("cancel_export")}>Cancelar</button>
        : <button type="button" aria-label="Fechar aviso" onClick={() => setStatus(null)}>×</button>}
    </div>}
  </div>;
}
