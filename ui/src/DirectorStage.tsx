import {verdictLabel} from './originality'
import {createContext,useContext,useLayoutEffect,useRef,useState,type Dispatch,type SetStateAction,type ReactNode} from 'react'
import {invoke} from "./ipc/invoke"
import {useStudio} from './stores/studioStore'
import {createPortal} from 'react-dom'
import {mountDirector,type DirectorFrame} from './liquid/director.js'
import template from './liquid/director.html?raw'
import type {ChatMsg} from './ipc/types'
import './liquid/load.css'

type Request={variation?:boolean;title:string;cancel:()=>Promise<void>;start:number;local:()=>Promise<void>;error?:string}
const DirectorUi=createContext<Dispatch<SetStateAction<Request|null>>>(()=>{})
export const useDirector=()=>useContext(DirectorUi)

// Continua montado durante a troca nativa de tela, inclusive se o Editor carregar rápido.
type Transport={toggle:()=>void;stop:()=>void}
export function DirectorProvider({children,toggle,stop}:{children:ReactNode}&Transport){
  const [request,show]=useState<Request|null>(null)
  const variation=useStudio(s=>s.variationProgress)
  const [completed,hold]=useState<typeof variation>(null)
  const [closed,hide]=useState<number>()
  useLayoutEffect(()=>{
    if(variation?.finished)hold(variation)
    else if(variation)hold(null)
  },[variation])
  const take=variation??completed
  const active=request??(take&&take.start!==closed?{
    title:take.title,start:take.start,variation:true,
    cancel:()=>invoke<void>('cancel_variation'),local:async()=>{}
  }:null)
  function close(){
    hide(active?.start)
    hold(null)
    show(null)
  }
  return <DirectorUi.Provider value={show}>{children}{active&&<DirectorStage key={active.start} request={active}
    toggle={toggle} stopAudio={stop} close={close} finished={!!take?.finished}/>}</DirectorUi.Provider>
}

const stages:Record<string,[number,string]>={
  thinking:[0,'Definindo a direção sonora'],review:[1,'Revisando o histórico'],
  ideation:[2,'Planejando os atos'],curation:[3,'Escolhendo gravações'],
  layers:[4,'Preparando as camadas'],designer:[4,'Aplicando a narrativa'],
  spatial:[4,'Posicionando os sons'],events:[4,'Distribuindo os eventos'],
  originality:[5,'Verificando a originalidade'],leveling:[7,'Calibrando o volume'],
  crossfades:[7,'Esculpindo crossfades'],remix:[8,'Conferindo a mixagem'],qa:[9,'Preparando o relatório'],
  report:[9,'Preparando o editor'],fidelity:[9,'Conferindo a narrativa']
}
function phase(m:ChatMsg):[number,string]|undefined{
  if(m.stage==='originality'&&(m.progress_pct??0)>=60)return [6,'Nivelando as camadas']
  if(m.stage==='originality'&&(m.progress_pct??0)===58)return [5,'Ajustando a composição']
  if(m.stage==='leveling'&&m.progress_pct===61)return [6,'Preparando as gravações']
  if(m.stage==='curation'&&(m.progress_pct??0)>40)return [4,'Refinando as camadas']
  return stages[m.stage]
}
const fmt=(seconds:number)=>Math.floor(seconds/60)+':'+String(Math.floor(seconds%60)).padStart(2,'0')
function Manual({action}:{action:Request['local']}){
  const prompt=useStudio(s=>s.manualPrompt)
  const [busy,setBusy]=useState(false),[feedback,say]=useState('')
  return <div className="ds-manual">{prompt&&<>
    <textarea readOnly aria-label="Pedido para o MCP" value={prompt}/>
    <button onClick={()=>navigator.clipboard.writeText(prompt).then(()=>say('Copiado'),()=>say('Selecione e copie o texto acima.'))}>Copiar pedido</button>
  </>}<button disabled={busy} onClick={async()=>{
    setBusy(true)
    try{await action()}catch(e){say(String(e))}finally{setBusy(false)}
  }}>Usar motor interno</button><span role="status">{feedback}</span></div>
}
const empty:ChatMsg[]=[]
function DirectorStage({request,toggle,stopAudio,close,finished}:{request:Request;toggle:()=>void;stopAudio:()=>void;close:()=>void;finished:boolean}){
  const playing=useStudio(s=>s.isPlaying||s.isBufferingPreview)
  const busy=useStudio(s=>s.variationBusy)
  const dismiss=useDirector()
  const pending=useStudio(s=>s.timelineComposition)
  const failure=useStudio(s=>s.timelineCompositionError)
  const [id,remember]=useState<string>()
  useLayoutEffect(()=>{if(pending)remember(pending.projectId)},[pending])
  const incoming=useStudio(s=>request.variation&&finished?s.project:s.project?.info.project_id===(pending?.projectId??id)?s.project:null)
  // Leituras assíncronas do mesmo projeto podem chegar fora de ordem.
  // Uma sessão com relatório e EDL confirmados não pode regredir na saída.
  const [latest,retain]=useState<typeof incoming>(null)
  const project=latest?.edl&&latest.report?latest:
    latest&&incoming&&latest.chat.length>incoming.chat.length&&!incoming.report?latest:incoming
  useLayoutEffect(()=>{if(project&&project!==latest)retain(project)},[project,latest])
  const variant=useStudio(s=>s.variationProgress)
  const chat=variant?.chat??project?.chat??empty
  const error=request.error||(!pending&&id&&failure)||''
  const done=request.variation?finished:!!(!pending&&!error&&project?.edl&&project.report)
  const waiting=pending?.waitingForMcp
  const stop=done||!!error
  const [cancelling,setCancelling]=useState(false)
  const [notice,setNotice]=useState('')
  async function cancel(){
    if(cancelling||stop)return
    setCancelling(true)
    setNotice('')
    try {await request.cancel()}
    catch(cause){setNotice(String(cause));setCancelling(false)}
  }
  // Completion is driven by the saved session, independently of WebView animations.
  const [held,holdResult]=useState(false)
  const openRef=useRef(close)
  useLayoutEffect(()=>{openRef.current=close})
  useLayoutEffect(()=>{
    if(!done||held)return
    const timer=window.setTimeout(()=>openRef.current(),2000)
    return ()=>window.clearTimeout(timer)
  },[done,held])
  const box=useRef<HTMLDialogElement>(null)
  const screen=useRef<DirectorFrame|null>(null)
  const [manual,setManual]=useState<HTMLElement|null>(null)
  useLayoutEffect(()=>()=>{screen.current?.dispose();screen.current=null},[])
  useLayoutEffect(()=>{
    const el=box.current!
    el.showModal()
    document.dispatchEvent(new Event('bruma-director'))
    el.focus({preventScroll:true})
    const guard=(e:KeyboardEvent)=>{
      if(e.key==='Escape'&&el.dataset.state==='error'){
        e.preventDefault();e.stopImmediatePropagation();dismiss(null);return
      }
      if(e.key==='Escape'&&el.dataset.state==='done'){
        e.preventDefault();e.stopImmediatePropagation();openRef.current();return
      }
      if(e.key==='Escape'||((e.ctrlKey||e.metaKey)&&['n','o','w',',','e','r'].includes(e.key.toLowerCase()))||e.key==='F5'){
        e.preventDefault();e.stopImmediatePropagation()
      }
    }
    window.addEventListener('keydown',guard,true)
    return ()=>{el.close();document.dispatchEvent(new Event("bruma-director"));window.removeEventListener('keydown',guard,true)}
  },[])
  function redo(){
    if(useStudio.getState().variationBusy)return
    stopAudio()
    close()
    void useStudio.getState().newVariation().catch(cause=>dismiss({...request,variation:false,error:String(cause)}))
  }
  const history=new Map<number,ChatMsg>()
  let current=0,name=request.variation?'Criando nova variação':'Preparando a cena',high:number|undefined,attempt=1
  for(const m of chat){
    if(m.progress_pct!=null)high=m.progress_pct
    const entry=phase(m)
    if(!entry)continue
    if(entry[0]<5&&current===5){
      attempt++
      history.clear()
    }
    ;[current,name]=entry
    history.set(current,m)

  }
  const pct=done?100:Math.max(0,Math.min(99,high??0))
  const stage=error?'Falha na composição':done?'Paisagem sonora pronta':cancelling?'Cancelando criação…':waiting?'Aguardando o MCP':name
  const raw=chat.at(-1)
  const detail=error||(done?'Paisagem sonora pronta para ouvir.':cancelling?'Interrompendo a montagem e limpando os arquivos temporários. Sua cena será mantida.':waiting?'Envie o pedido ao assistente ou use o motor interno.':raw?.message||(request.variation?'Mantendo título, narrativa e duração. O original será preservado.':'Conferindo os ajustes do projeto e as gravações disponíveis.'))
  const orig=project?.report?.originality
  const message=history.get(6)?.message??history.get(5)?.message??''
  const reuse=orig?.max_source_reuse_pct??message.match(/reuso máximo de trechos\s+(\d+(?:[.,]\d+)?)%/i)?.[1]
  const distance=orig?.creative_distance??message.match(/distância criativa\s+(\d+(?:[.,]\d+)?)/i)?.[1]
  const target=project?.edl?.target_lufs??history.get(2)?.message.match(/intensidade [^)]+\):[\s\S]*alvo\s+(-?\d+(?:[.,]\d+)?)\s+LUFS/i)?.[1]
  const value=(v:string|number|undefined,unit='')=>v==null?'—':String(v).replace('.',',')+unit
  // Keep separate stages such as leveling and crossfades even when they
  // share a progress range. Collapse only consecutive updates of one step.
  const rows:{label:string;summary:string;time:string}[]=[]
  for(const m of chat){
    const entry=phase(m)
    if(!entry)continue
    const label=entry[1]
    const stamp=Date.parse(m.ts)-Math.floor(request.start/1000)*1000
    if(rows.at(-1)?.label===label)rows.pop()
    rows.push({label,summary:m.message,time:stamp>=0?fmt(stamp/1000):''})
  }
  const log=chat.map(m=>[m.ts,m.kind,m.agent_role,m.stage,m.message,m.diff_summary].filter(Boolean).join(' · '))
  if(error)log.push(error)
  const view={
    title:request.title,stage,start:request.start,pct,cancelling,done,error,notice,
    canCancel:!stop&&!cancelling&&(!request.variation||!!variant?.chat)&&pct<94,
    cancel,back:()=>dismiss(null),paused:!!(waiting||cancelling||error),
    playing,busy,toggle,redo,open:close,hold:()=>holdResult(true),
    detail:done&&project?.edl?[
      orig?verdictLabel(orig)+' · reuso '+orig.max_source_reuse_pct.toFixed(1).replace('.',',')+'%, distância criativa '+orig.creative_distance.toFixed(2):'Mixagem concluída',
      value(target,' LUFS'),project.edl.tracks.length+' faixas'
    ].join(' · '):detail,
    reuse:value(typeof reuse==='number'?reuse.toFixed(1):reuse,'%'),distance:value(distance),lufs:value(target,' LUFS'),
    footer:[request.variation?'Variação':'',attempt>1?'Tentativa '+attempt:'',project?.edl&&project.edl.tracks.length+' faixas',project?.edl&&project.edl.sample_rate/1000+' kHz',project&&Math.round(project.info.duration_sec/60)+' min'].filter(Boolean).join(' · '),
    log,rows
  }
  useLayoutEffect(()=>{screen.current?.update(view)})
  return <dialog id="load2" ref={box} onCancel={e=>e.preventDefault()}
    data-state={error?'error':done?'done':cancelling?'cancelling':waiting?'waiting':'running'} aria-label="Diretor de som">
    <iframe title="Diretor de som" srcDoc={template} onLoad={event=>{
      const frame=event.currentTarget
      if(!frame.contentDocument?.getElementById('card-shell'))return
      screen.current?.dispose()
      screen.current=mountDirector(frame)
      screen.current.update(view)
      setManual(frame.contentDocument.getElementById('manual'))
    }}/>
    {manual&&waiting&&!cancelling&&createPortal(<Manual action={request.local}/>,manual)}
  </dialog>
}
