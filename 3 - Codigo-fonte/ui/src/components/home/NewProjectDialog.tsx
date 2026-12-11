import { useRef, useState, type CSSProperties, type ReactNode } from "react";
import { open as openDialog } from "@tauri-apps/plugin-dialog";
import { useStudio } from "../../stores/studioStore";
import { SENSATIONS } from "../intake/sensations";
import { StudioVaultPanel } from "../intake/StudioLibrary";
import type { SensationId } from "../../ipc/types";
import { Icon } from "../apple/Icon";
import { readTheme } from "./HomeScreen";
import "./home.css";

const spark = <svg viewBox="0 0 24 24" aria-hidden="true"><path d="M12 2c.6 4.8 2.9 7.4 8 8-5.1.6-7.4 3.2-8 8-.6-4.8-2.9-7.4-8-8 5.1-.6 7.4-3.2 8-8zM19 15c.3 2 1.2 3 3 3.2-1.8.3-2.7 1.2-3 3.2-.3-2-1.2-2.9-3-3.2 1.8-.2 2.7-1.2 3-3.2z" /></svg>;

/** Escolhe o modelo de IA de uma função (mesma regra dos Ajustes: imagem só com modelos de visão). */
function RoleModel({ role, label }: { role: string; label: string }) {
  const models = useStudio(state => state.aiModels);
  const setAgentModel = useStudio(state => state.setAgentModel);
  const [error, setError] = useState("");
  const entry = models?.roles.find(item => item.role === role);
  if (!models || !entry) return null;
  const providers = (models.providers ?? []).filter(item => role === "diretor" || item.id !== "interno");
  const usable = (model: (typeof models.models)[number]) => role !== "descritor_imagem" || model.vision || model.runtime === "mcp_host";
  return <label className="np-field np-ai">{label}
    <select className="np-select" value={entry.model} title={error || undefined}
      onChange={event => { setError(""); void setAgentModel(role, event.target.value).catch(cause => setError(String(cause))); }}>
      {role==="descritor_imagem"&&<option value="studio-builtin">Local · sem envio</option>}{providers.map(provider => {
        const list = models.models.filter(model => (model.provider ?? "claude") === provider.id && usable(model));
        return list.length ? <optgroup key={provider.id} label={provider.label + (provider.available ? "" : " (não instalado)")}>
          {list.map(model => <option key={model.id} value={model.id}>{model.label}</option>)}
        </optgroup> : null;
      })}
    </select>
  </label>;
}

/** Pop-up "Novo projeto": dados do projeto em cima e, no modo diretor, o Diretor de som embaixo. */
export function NewProjectDialog({ mode, name, onName, durationSeconds, onDuration, location, onLocation,
  sensation, onSensation, notes, onNotes, loopSeconds, onLoop, onCancel, onCreate, children }: {
  mode: "director" | "manual"; name: string; onName: (name: string) => void;
  durationSeconds: number; onDuration: (seconds: number) => void;
  location: string; onLocation: (folder: string) => void;
  sensation?: string; onSensation: (id: SensationId) => void; notes: string; onNotes: (text: string) => void;
  loopSeconds: number; onLoop: (seconds: number) => void;
  onCancel: () => void; onCreate: () => void; children?: (cancel: () => void) => ReactNode;
}) {
  const nameInput = useRef<HTMLInputElement>(null);
  const hours = Math.floor(durationSeconds / 3600);
  const minutes = Math.floor(durationSeconds / 60) % 60;

  function close(after:()=>void){after()}
  async function browse() {
    const folder = await openDialog({ directory: true, multiple: false, defaultPath: location || undefined, title: "Onde salvar o projeto" }).catch(() => null);
    if (typeof folder === "string") onLocation(folder);
  }

  return <div className={"np-layer compose-page home-theme-"+readTheme()}>
    <section className="np-panel" role="dialog" aria-modal="true" aria-labelledby="np-title">
    <header className="composer-top"><img src="/bruma.png" width="38" alt=""/><h2 id="np-title">Novo projeto</h2>
    <button className="quit" onClick={onCancel} aria-label="Fechar novo projeto">Fechar</button></header>
    <div className="composer-body">
    <div className="scene-col"><h3>Diretor de som</h3>{children?.(onCancel)}</div>
    <div className="option-col"><h3>Projeto</h3>
          <div className="np-fields">
        <label className="np-field">Nome do projeto
          <input ref={nameInput} name="project-name" placeholder="Usar o título do vídeo" autoComplete="off" className="np-input" value={name} maxLength={100} onChange={event => onName(event.target.value)} />
        </label>
        <div className="np-field" role="group" aria-label="Duração">Duração
          <div className="np-duration">
            <label><input type="number" aria-label="Horas" min={1} max={10} value={hours}
              onChange={event => onDuration(+event.target.value * 3600 + minutes * 60)} />h</label>
            <label><input type="number" aria-label="Minutos" min={0} max={59} value={minutes}
              onChange={event => onDuration(hours * 3600 + +event.target.value * 60)} />min</label>
            {[1, 3, 5, 7, 9, 10].map(hour => <button key={hour} type="button" className="np-hour" aria-pressed={durationSeconds === hour * 3600}
              onClick={() => onDuration(hour * 3600)}>{hour}h</button>)}
          </div>
        </div>
        {mode === "director" && <div className="np-ai-pair">
          <RoleModel role="descritor_imagem" label="IA da imagem" />
          <RoleModel role="diretor" label="IA da direção do som" />
        </div>}
        <div className="np-field">Sensação
          <div className="np-sensations" role="radiogroup" aria-label="Sensação">
            {SENSATIONS.map(item => <button key={item.id} type="button" role="radio" aria-checked={item.id === sensation}
              title={item.note} style={{ "--tint": item.color } as CSSProperties} onClick={() => onSensation(item.id)}>
              <Icon name={item.icon} size={15} />{item.label}
            </button>)}
          </div>
          <small className="preset-hint">{SENSATIONS.find(a=>a.id===sensation)?.note} · {SENSATIONS.find(a=>a.id===sensation)?.targetLufs} no nível normal</small>
        </div>
        <label className="np-field">Orientação adicional
          <input name="extra-notes" autoComplete="off" className="np-input" maxLength={320} value={notes} placeholder="Ex.: mais vento, sem trovões, chuva abafada…"
            onChange={event => onNotes(event.target.value)} />
        </label>
        <label className="np-field">Loop na exportação
          <select className="np-select" value={loopSeconds} onChange={event => onLoop(Number(event.target.value))}>
            <option value={0}>Desligado</option><option value={180}>3 min finais</option><option value={300}>5 min finais</option>
          </select>
        </label>
      </div>

    <details className="library-options"><summary>Local e acervo</summary>        {mode === "director" && <div className="np-field">Local
          <button type="button" className="np-input np-local" onClick={() => void browse()} title={location || "Pasta padrão do Bruma"}>
            <Icon name="folder" size={16} /><span>{location || "Dados-v1"}</span>
            {location && <i role="button" tabIndex={0} aria-label="Voltar para Dados-v1" className="np-clear"
              onClick={event => { event.stopPropagation(); onLocation(""); }}
              onKeyDown={event => { if (event.key === "Enter" || event.key === " ") { event.preventDefault(); event.stopPropagation(); onLocation(""); } }}>×</i>}
            <span className="np-small-btn">Procurar…</span>
          </button>
        </div>}
<StudioVaultPanel/></details>
    {mode==="manual"&&<button onClick={()=>close(onCreate)}>{spark}Criar</button>}
    </div></div></section></div>
}
