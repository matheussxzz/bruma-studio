import {chooseAi} from '../../chooseAi'
import { useLayoutEffect, useRef, useState, type ReactNode } from "react";
import { open as openDialog } from "@tauri-apps/plugin-dialog";
import { useStudio } from "../../stores/studioStore";
import { SENSATIONS } from "../intake/sensations";
import { StudioVaultPanel } from "../intake/StudioLibrary";
import type { SensationId } from "../../ipc/types";
import { Icon } from "../apple/Icon";
import {Choice,useSheen} from '../../liquid/Primitives'
import "./home.css";

const moodNotes:Record<SensationId,string>={
  dormir_profundo:'Chuva suave no início, agudos discretos e transições graduais.',
  relaxar:'A chuva ganha corpo aos poucos e volta a um ritmo leve.',
  acalmar:'Pouca variação de intensidade e transições suaves, sem trovões.',
  foco:'Chuva uniforme e presente para cobrir distrações.',
  meditar:'Chuva leve e espaçada, com pouca variação e sem trovões.',
  tempestade:'Chuva intensa, rajadas e trovões quando a cena permite.'
}

const spark = <svg viewBox="0 0 24 24" aria-hidden="true"><path d="M12 2c.6 4.8 2.9 7.4 8 8-5.1.6-7.4 3.2-8 8-.6-4.8-2.9-7.4-8-8 5.1-.6 7.4-3.2 8-8zM19 15c.3 2 1.2 3 3 3.2-1.8.3-2.7 1.2-3 3.2-.3-2-1.2-2.9-3-3.2 1.8-.2 2.7-1.2 3-3.2z" /></svg>;

/** Escolhe o modelo de IA de uma função (mesma regra dos Ajustes: imagem só com modelos de visão). */
function RoleModel({ role, label }: { role: string; label: string }) {
  const models = useStudio(state => state.aiModels);
  const issue=useStudio(state=>state.aiError)
  const [error, setError] = useState("");
  const entry = models?.roles.find(item => item.role === role);
  const ciMode=useCreativeMode()
  const [saving,setSaving]=useState(false)
  const [waitAi,setWaitAi]=useState(()=>localStorage.getItem('bruma.waitAi')==='true')
  const image=role==='descritor_imagem'
  async function change(value:string){
    setSaving(true)
    setError('')
    try{
      await chooseAi(role,value)
    }catch(cause){setError(String(cause))}finally{setSaving(false)}
  }
  if (!models || !entry) return <div role="alert">{label} · {issue||'Carregando modelos…'} <button type="button" onClick={()=>void useStudio.getState().loadAiModels()}>Recarregar</button></div>;
  const providers = (models.providers ?? []).filter(item => role === "diretor" || item.id !== "interno");
  const usable = (model: (typeof models.models)[number]) => role !== "descritor_imagem" || model.vision || model.runtime === "mcp_host";
  const value=image&&ciMode.vision?(ciMode.mode==='Automático'?'qwen-auto':'qwen-'+ciMode.model):!image&&ciMode.internal?'studio-builtin':entry.model
  const runtime=models.models.find(m=>m.id===value)?.runtime
  return <div><label className="np-field np-ai">{label}
    <Choice className="np-select" value={value} disabled={saving} title={error || undefined}
      onChange={event => void change(event.target.value)}>
      {image&&<optgroup label="Neste computador"><option value="qwen-4B">Qwen3-VL 4B · local</option><option value="qwen-2B">Qwen3-VL 2B · local</option><option value="qwen-auto">Qwen automático · direção local</option></optgroup>}
      {role==="descritor_imagem"&&<option value="studio-builtin">Local · sem envio</option>}{providers.map(provider => {
        const list = models.models.filter(model => (model.provider ?? "claude") === provider.id && usable(model));
        return list.length ? <optgroup key={provider.id} label={provider.label + (provider.available ? "" : " (não instalado)")}>
          {list.map(model => <option key={model.id} value={model.id}>{model.runtime==='mcp_host'?model.label+' · MCP':(provider.id==='claude'||provider.id==='codex'?provider.label+' · ':'')+model.label}</option>)}
        </optgroup> : null;
      })}
    </Choice>
    {error&&<small role="alert">{error}</small>}
    {runtime==='mcp_host'&&<small>Use o chat externo via MCP.{image?' Cole o título e a narrativa aqui.':''}</small>}
  </label>
  {!image&&runtime&&runtime!=='mcp_host'&&runtime!=='builtin'&&<label className="np-wait"><input type="checkbox" checked={waitAi} onChange={e=>{localStorage.setItem('bruma.waitAi',String(e.target.checked));setWaitAi(e.target.checked)}}/>Esperar a IA ajustar volumes e posições (1 a 2 min)</label>}
  </div>;
}

function FolderField({ label, value, fallback, hint, title, onChange }: {
  label: string; value: string; fallback: string; hint?: string; title: string; onChange: (folder: string) => void;
}) {
  async function browse() {
    const folder = await openDialog({ directory: true, multiple: false, defaultPath: value || undefined, title }).catch(() => null);
    if (typeof folder === "string") onChange(folder);
  }
  return <div className="np-field">{label}
    <button type="button" className="np-input np-local" aria-label={label + ": " + (value || fallback) + ". Procurar pasta"} onClick={() => void browse()} title={value || fallback}>
      <Icon name="folder" size={16} /><span>{value || fallback}</span>
      {value && <i role="button" tabIndex={0} aria-label={"Voltar para " + fallback} className="np-clear"
        onClick={event => { event.stopPropagation(); onChange(""); }}
        onKeyDown={event => { if (event.key === "Enter" || event.key === " ") { event.preventDefault(); event.stopPropagation(); onChange(""); } }}>×</i>}
      <span className="np-small-btn">Procurar…</span>
    </button>
    {hint && <small className="np-hint">{hint}</small>}
  </div>;
}

/** Pop-up "Novo projeto": dados do projeto em cima e, no modo diretor, o Diretor de som embaixo. */
export function NewProjectDialog({ mode, name, onName, durationSeconds, onDuration, location, onLocation, exportDir, onExportDir,
  sensation, preferred = [], onSensation, notes, onNotes, loopSeconds, onLoop, onCancel, onCreate, children }: {
  mode: "director" | "manual"; name: string; onName: (name: string) => void;
  durationSeconds: number; onDuration: (seconds: number) => void;
  location: string; onLocation: (folder: string) => void;
  exportDir: string; onExportDir: (folder: string) => void;
  sensation?: string; preferred?: SensationId[]; onSensation: (id: SensationId) => void; notes: string; onNotes: (text: string) => void;
  loopSeconds: number; onLoop: (seconds: number) => void;
  onCancel: () => void; onCreate: () => void; children?: (cancel: () => void, footer: HTMLDivElement | null) => ReactNode;
}) {
  const [footer,setFooter]=useState<HTMLDivElement|null>(null)
  const dialog = useRef<HTMLElement>(null);
  useLayoutEffect(() => {
    dialog.current?.focus({ preventScroll: true });
  }, []);
  const [draft, setDraft] = useState<{field:"Horas"|"Minutos";value:string}>()
  const hours = Math.floor(durationSeconds / 3600);
  const minutes = Math.floor(durationSeconds / 60) % 60;

  function close(after:()=>void){after()}
  const active=SENSATIONS.find(item=>item.id===sensation)
  const ref=useSheen()
  return <div id="create2" className="compose-page lg2" ref={ref} onKeyDown={e=>{
    if(e.key==='Tab'&&!document.querySelector('.menu2,.settings-modal')){
      const elements=Array.from(e.currentTarget.querySelectorAll<HTMLElement>('button,input,textarea,summary,[tabindex="0"],select'))
        .filter(el=>el.tabIndex>=0&&!el.matches(':disabled')&&!el.closest('[inert]')&&el.getClientRects().length)
      const first=elements[0],last=elements[elements.length-1]
      if(first&&last&&((e.shiftKey&&document.activeElement===first)||(!e.shiftKey&&document.activeElement===last))){
        e.preventDefault()
        if(e.shiftKey)last.focus()
        else first.focus()
      }
    }
    if(e.key==='Escape'&&!document.querySelector('.menu2,.director-stage,.settings-modal,:popover-open')){e.stopPropagation();onCancel()}
  }}>
    <section ref={dialog} className="glass-modal" tabIndex={-1} role="dialog" aria-modal="true" aria-label="Novo projeto">
    <div className="composer-body">
    <div className="scene-col">
    <div className="scene-scroll">
    <header className="hero-top"><span><img src="/bruma.png" width="28" alt=""/>Diretor de som</span>
    <button onClick={onCancel} aria-label="Fechar novo projeto">×</button></header>
    {children?.(onCancel,footer)}
    </div>
    <section className="mood-panel" aria-label="Presets de som">
      <div className="mood-head"><strong>Sensação</strong>
        {active&&<span title="Referência do preset em intensidade equilibrada">Alvo base · {active.targetLufs.replace('.',',')}</span>}
      </div>
      <div className="np-sensations" role="radiogroup" aria-label="Sensação" aria-describedby="mood-tip"
        onKeyDown={e=>{
          const keys=['ArrowLeft','ArrowUp','ArrowRight','ArrowDown','Home','End']
          if(!keys.includes(e.key))return
          e.preventDefault();e.stopPropagation()
          const n=SENSATIONS.length,i=SENSATIONS.findIndex(m=>m.id===sensation)
          const next=e.key==='Home'?0:e.key==='End'?n-1:(i+n+(keys.indexOf(e.key)<2?-1:1))%n
          onSensation(SENSATIONS[next].id)
          ;(e.currentTarget.children[next] as HTMLButtonElement).focus({preventScroll:true})
        }}>
        {SENSATIONS.map((item,i)=><button key={item.id} type="button" role="radio"
          aria-checked={item.id===sensation} tabIndex={(active?active===item:i===0)?0:-1}
          title={item.note + (preferred.includes(item.id) ? " · preferida deste canal" : "")} onClick={()=>onSensation(item.id)}>
          <Icon name={item.icon} size={15}/>{item.label}{preferred.includes(item.id) && <i className="np-liked" aria-label="preferida deste canal">★</i>}
        </button>)}
      </div>
      <p id="mood-tip" className="preset-hint" aria-live="polite">{active?moodNotes[active.id]:'Escolha como a chuva deve evoluir.'}</p>
    </section>
    </div>
    <div className="option-col">
    <div><h3>Novo projeto</h3><Creative compact/>
          <div className="np-fields">
        <label className="np-field">Nome do projeto
          <input name="project-name" placeholder="Usar o título do vídeo" autoComplete="off" className="np-input" value={name} maxLength={100} onChange={event => onName(event.target.value)} />
        </label>
        <div className="np-field" role="group" aria-label="Duração">Duração
          <div className="np-duration">
            {(["Horas","Minutos"] as const).map(field=>{
              const hour=field==="Horas"
              const limit=hour?11:59
              const value=hour?hours:minutes
              const apply=(raw:string)=>{
                if(!raw && value===0)return
                const n=Math.min(limit,Number(raw||0))
                onDuration(hour?n*3600+minutes*60:hours*3600+n*60)
              }
              return <label key={field}><input aria-label={field} inputMode="numeric" maxLength={2}
                value={draft?.field===field?draft.value:String(value)}
                onFocus={e=>{setDraft({field,value:String(value)});e.currentTarget.select()}}
                onChange={e=>{const str=e.target.value.replace(/\D/g,'').replace(/^0+(?=\d)/,'');setDraft({field,value:str})}}
                onBlur={e=>{apply(e.currentTarget.value);setDraft(undefined)}}
                onKeyDown={e=>{
                  if(e.key==="Enter"){
                    e.preventDefault()
                    dialog.current?.focus({preventScroll:true})
                  }
                }}/>{hour?'h':'min'}</label>
            })}
            {[1, 3, 5, 7, 9, 10].map(hour => <button key={hour} type="button" className="np-hour" aria-pressed={durationSeconds === hour * 3600}
              onClick={() => onDuration(hour * 3600)}>{hour}h</button>)}
          </div>
        </div>
        {mode === "director" && <div className="np-ai-pair">
          <RoleModel role="descritor_imagem" label="IA da imagem" />
          <RoleModel role="diretor" label="IA da direção do som" />
        </div>}
        <label className="np-field">Orientação adicional
          <input name="extra-notes" autoComplete="off" className="np-input" maxLength={320} value={notes} placeholder="Ex.: mais vento, sem trovões, chuva abafada…"
            onChange={event => onNotes(event.target.value)} />
        </label>
        <label className="np-field">Loop na exportação
          <Choice className="np-select" value={loopSeconds} onChange={event => onLoop(Number(event.target.value))}>
            <option value={0}>Desligado</option><option value={180}>3 min finais</option><option value={300}>5 min finais</option>
          </Choice>
        </label>
      </div>

    </div><div className="library-options"><h3>Local e acervo</h3>
        {mode === "director" && <div className="np-fields">
          <FolderField label="Áudio final e áudios usados" value={exportDir} fallback="Pasta de exportação dos Ajustes" title="Onde guardar o áudio final e os áudios usados" onChange={onExportDir}
            hint={exportDir ? "Ao exportar, o áudio final e uma cópia das gravações usadas vão para esta pasta." : "Escolha uma pasta para guardar também uma cópia das gravações usadas."} />
          <FolderField label="Projeto" value={location} fallback="Dados-v1" title="Onde salvar o projeto" onChange={onLocation} />
        </div>}
<StudioVaultPanel searchable/></div>
    {mode==="manual"&&<button onClick={()=>close(onCreate)}>{spark}Criar</button>}
    </div></div><div className="project-footer" ref={setFooter}/></section></div>
}
import {Creative,useCreativeMode} from '../../Creative'
