import {createContext,memo,useContext,useEffect,useLayoutEffect,useRef,useState,type Dispatch,type SetStateAction,type ReactNode} from 'react'
import {useStudio} from './stores/studioStore'
import {useSheen} from './liquid/Primitives'
import {DirectorCanvas} from './liquid/DirectorCanvas'
import type {ChatMsg} from './ipc/types'
import './liquid/load.css'

type Request={title:string;cancel:()=>Promise<void>;start:number;local:()=>Promise<void>;error?:string}
const DirectorUi=createContext<Dispatch<SetStateAction<Request|null>>>(()=>{})
export const useDirector=()=>useContext(DirectorUi)

// Continua montado durante a troca nativa de tela, inclusive se o Editor carregar rápido.
export function DirectorProvider({children}:{children:ReactNode}){
  const [request,show]=useState<Request|null>(null)
  return <DirectorUi.Provider value={show}>{children}{request&&<DirectorStage request={request}/>}</DirectorUi.Provider>
}

const labels=[
  'Direção sonora','Histórico de projetos','Planejamento dos atos','Seleção das gravações',
  'Montagem das camadas','Originalidade','Nivelamento','Calibração do volume','Qualidade da mixagem','Relatório e editor'
]
const stages:Record<string,[number,string]>={
  thinking:[0,'Definindo a direção sonora'],review:[1,'Revisando o histórico'],
  ideation:[2,'Planejando os atos'],curation:[3,'Escolhendo gravações'],
  layers:[4,'Preparando as camadas'],designer:[4,'Aplicando a narrativa'],
  spatial:[4,'Posicionando os sons'],events:[4,'Distribuindo os eventos'],
  originality:[5,'Verificando a originalidade'],leveling:[7,'Calibrando o volume'],
  remix:[8,'Conferindo a mixagem'],qa:[9,'Preparando o relatório'],
  report:[9,'Preparando o editor'],fidelity:[9,'Conferindo a narrativa']
}
function phase(m:ChatMsg):[number,string]|undefined{
  if(m.stage==='originality'&&(m.progress_pct??0)>=60)return [6,'Nivelando as camadas']
  if(m.stage==='originality'&&(m.progress_pct??0)===58)return [5,'Ajustando a composição']
  if(m.stage==='curation'&&(m.progress_pct??0)>40)return [4,'Refinando as camadas']
  return stages[m.stage]
}
const fmt=(seconds:number)=>Math.floor(seconds/60)+':'+String(Math.floor(seconds%60)).padStart(2,'0')
const Clock=memo(function Clock({start,stop}:{start:number;stop:boolean}){
  const [time,tick]=useState(0)
  useEffect(()=>{
    if(stop)return
    const id=setInterval(()=>tick(Math.floor((Date.now()-start)/1000)),1000)
    return()=>clearInterval(id)
  },[start,stop])
  return <time aria-label="Tempo decorrido">{fmt(time)}</time>
})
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
function DirectorStage({request}:{request:Request}){
  const dismiss=useDirector()
  const pending=useStudio(s=>s.timelineComposition)
  const failure=useStudio(s=>s.timelineCompositionError)
  const [id,remember]=useState<string>()
  useLayoutEffect(()=>{if(pending)remember(pending.projectId)},[pending])
  const incoming=useStudio(s=>s.project?.info.project_id===(pending?.projectId??id)?s.project:null)
  // Leituras assíncronas do mesmo projeto podem chegar fora de ordem.
  // Uma sessão com relatório e EDL confirmados não pode regredir na saída.
  const [latest,retain]=useState<typeof incoming>(null)
  const project=latest?.edl&&latest.report?latest:
    latest&&incoming&&latest.chat.length>incoming.chat.length&&!incoming.report?latest:incoming
  useLayoutEffect(()=>{if(project&&project!==latest)retain(project)},[project,latest])
  const chat=project?.chat??empty
  const error=request.error||(!pending&&id&&failure)||''
  const done=!!(!pending&&!error&&project?.edl&&project.report)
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
  const [expanded,expand]=useState(false), [log,showLog]=useState(false)
  const box=useRef<HTMLDialogElement>(null), ref=useSheen(stop)
  const list=useRef<HTMLDivElement>(null), tail=useRef(true)
  useLayoutEffect(()=>{
    const el=box.current!
    el.showModal()
    el.focus({preventScroll:true})
    const guard=(e:KeyboardEvent)=>{
      if(e.key==='Escape'||((e.ctrlKey||e.metaKey)&&['n','o','w',',','e','r'].includes(e.key.toLowerCase()))||e.key==='F5'){
        e.preventDefault();e.stopImmediatePropagation()
      }
    }
    window.addEventListener('keydown',guard,true)
    return ()=>{el.close();window.removeEventListener('keydown',guard,true)}
  },[])
  useLayoutEffect(()=>{
    if(!done)return
    const el=box.current!
    // O editor já foi aberto pelo store. A saída visual não controla a navegação.
    if(document.hidden||document.documentElement.matches('.still,.window-minimized')||matchMedia('(prefers-reduced-motion: reduce)').matches){
      dismiss(null);return
    }
    const out=el.animate([{opacity:1,offset:0},{opacity:1,offset:.68},{opacity:0}],{duration:530,fill:'forwards'})
    const finish=()=>dismiss(null)
    out.onfinish=finish
    document.addEventListener('visibilitychange',finish)
    return()=>{out.onfinish=null;out.cancel();document.removeEventListener('visibilitychange',finish)}
  },[done,dismiss])
  const history=new Map<number,ChatMsg>()
  let current=0,name='Preparando a cena',high:number|undefined,attempt=1
  for(const m of chat){
    if(m.progress_pct!=null)high=Math.max(high??0,m.progress_pct)
    const entry=phase(m)
    if(!entry)continue
    if(entry[0]<5&&current===5){
      attempt++
      history.clear()
    }
    ;[current,name]=entry
    history.set(current,m)
    if(current===6)history.set(5,m)
  }
  const pct=done?100:Math.min(99,high??0)
  const stage=error?'Falha na composição':done?'Mixagem pronta':cancelling?'Cancelando criação…':waiting?'Aguardando o MCP':name
  const detail=error||(done?'Abrindo a sessão no editor.':cancelling?'Interrompendo a montagem e limpando os arquivos temporários. Sua cena será mantida.':waiting?'Envie o pedido ao assistente ou use o motor interno.':chat.at(-1)?.message||'Conferindo os ajustes do projeto e as gravações disponíveis.')
  const progress=done||high!=null?String(pct).replace('.',',')+'%':'—'
  const orig=project?.report?.originality
  const message=history.get(5)?.message??''
  const reuse=orig?.max_source_reuse_pct??message.match(/reuso máximo de trechos\s+(\d+(?:[.,]\d+)?)%/i)?.[1]
  const distance=orig?.creative_distance??message.match(/distância criativa\s+(\d+(?:[.,]\d+)?)/i)?.[1]
  const target=project?.edl?.target_lufs??history.get(2)?.message.match(/intensidade [^)]+\):[\s\S]*alvo\s+(-?\d+(?:[.,]\d+)?)\s+LUFS/i)?.[1]
  const notes=[
    'Interpretando a cena e as preferências do projeto.',
    'Comparando as escolhas dos projetos anteriores.',
    'Definindo a intensidade e a evolução do som.',
    'Buscando fontes compatíveis no acervo.',
    'Combinando texturas, posições e microeventos.',
    'Comparando trechos e decisões criativas.',
    'Preparando o áudio e conferindo o volume a cada 15 minutos.',
    'Estimando o ganho da mixagem para o alvo do projeto.',
    'Medindo volume, picos, fase e emendas em uma amostra.',
    'Reunindo os resultados da análise para o editor.'
  ]
  const value=(v:string|number|undefined,unit='')=>v==null?'—':String(v).replace('.',',')+unit
  useLayoutEffect(()=>{
    const el=list.current
    if(!expanded||!el)return
    if(log){if(tail.current)el.scrollTop=el.scrollHeight}
    else {
      const row=el.querySelector<HTMLElement>('[aria-current]')
      if(row)el.scrollTop=row.offsetTop-el.clientHeight*.6
    }
  },[expanded,log,chat.length,current,done])
  return <dialog className="director-stage lg2" id="load2" ref={box} onCancel={e=>e.preventDefault()}
    data-state={error?'error':done?'done':cancelling?'cancelling':waiting?'waiting':'running'} aria-label="Diretor de som">
    <div className="ds-sky" aria-hidden><i style={{opacity:error?0:1-pct/100}}/><i style={{opacity:error?0:pct/100}}/></div>
    <DirectorCanvas running={!stop&&!waiting&&!cancelling} expanded={expanded} pct={pct}/>
    <div className="ds-card" ref={ref}>
      <div className="ds-rim"/><div className="ds-glint"/>
      <header>
        <div className="ds-icon" aria-hidden>
          <div className="ds-bars">{[5,9,13,16,20,16,13,9,5].map((h,i)=><i key={i} style={{height:h,animationDelay:-i*.21+'s',animationDuration:.54+i%4*.12+'s'}}/>)}</div>
          {stop&&<svg viewBox="0 0 32 32"><path d={done?'M5 16L13 24L28 8':'M16 6V19 M16 25v.1'}/></svg>}
        </div>
        <div className="ds-name"><div><i/>Diretor de som{attempt>1?' · Tentativa '+attempt:''}</div>
          <div role="status"><h1 key={stage}>{stage}</h1></div>
        </div><Clock start={request.start} stop={stop}/>
      </header>
      <p title={request.title}>{request.title}</p>
      <div className="ds-track" role="progressbar" aria-label="Composição" aria-valuemin={0} aria-valuemax={100}
        aria-valuenow={high!=null||done?pct:undefined} aria-valuetext={stage+' '+progress}>
        {Array.from({length:8},(_,i)=>{
          const v=Math.max(0,Math.min(1,pct*.08-i))
          const tip=value(i*12.5)+'–'+value((i+1)*12.5,'%')+' · '+(v===1?'Concluído':i===Math.floor(pct*.08)?stage:'Pendente')
          return <div key={i} tabIndex={0} aria-label={tip} data-tip={tip} className={i===Math.floor(pct*.08)?'active':''}>
            <b style={{transform:'scaleX('+v+')'}}/>
          </div>
        })}
      </div>
      <div className="ds-status"><span aria-hidden>✧</span><div key={detail} role={error?'alert':undefined}>{!stop&&!waiting&&!cancelling&&current>=6&&current<9&&<b className="ds-task">{notes[current]}</b>}{detail}</div><strong>{progress}</strong></div>
      {notice&&!stop&&<div role="alert" className="ds-notice">{notice}</div>}
      {waiting&&!cancelling&&<Manual action={request.local}/>}
      <div className="ds-actions">
        <button aria-controls="ds-details" aria-expanded={expanded} onClick={()=>expand(!expanded)}><svg width="12" height="12" viewBox="0 0 12 12"><path d="M4 2l4 4-4 4"/></svg>{expanded?'Ocultar progresso':'Ver progresso'}</button>
        {!stop&&pct<94&&<button className="ds-cancel" disabled={cancelling} onClick={cancel}
          title="Interromper e voltar ao novo projeto mantendo a cena e os ajustes">
          {cancelling?'Cancelando…':'Cancelar'}
        </button>}
        {!!error&&<button onClick={()=>dismiss(null)}>Voltar ao projeto</button>}
      </div>
      <div id="ds-details" inert={!expanded}><div><div className="ds-panel">
        <canvas className="ds-wave" aria-hidden/>
        <div className="ds-stats">
          <div>Reuso máx.<b>{value(reuse,'%')}</b></div><div>Distância criativa<b>{value(distance)}</b></div><div>Loudness alvo<b>{value(target,' LUFS')}</b></div>
        </div>
        <div className="ds-switch">{['Etapas','Log'].map((label,i)=><button key={label} aria-pressed={log===!!i} onClick={()=>showLog(!!i)}>{label}</button>)}</div>
        <div className="ds-list" ref={list} tabIndex={0} onScroll={e=>{
          const el=e.currentTarget
          if(log)tail.current=el.scrollHeight-el.scrollTop-el.clientHeight<22
        }}>
          {log?(chat.length?chat.map((m,i)=><div className="ds-line" key={i}><b>{m.agent_role} · {m.stage} · {m.ts}</b>{m.message}</div>):'Aguardando a primeira mensagem do motor.'):
            labels.map((label,i)=>{
              const m=history.get(i),active=i===current&&!done
              if(!m&&i<current&&!active)return null
              const stamp=m?Date.parse(m.ts)-Math.floor(request.start/1000)*1000:NaN
              const leveled=i===6&&m?history.get(7)?.message:undefined
              const warned=leveled?.startsWith('Não consegui')||i===5&&m?.progress_pct===58
              const summary=active?(error||waiting?detail:notes[i]):
                leveled??(i===7||i===8?notes[i]:m?.message)
              return <div className="ds-item" key={label} aria-current={active?'step':undefined} data-past={!!m&&!active} data-warning={!!warned}>
                <i>{active?(error?'!':''):warned?'!':m?'✓':''}</i><div><b>{active?stage:label}</b>{summary&&<small title={summary}>{summary}</small>}</div>
                {stamp>0&&<time title="Tempo desde o início">{fmt(stamp/1000)}</time>}
              </div>
            })}
        </div>
        {project&&<footer>{[project.edl&&project.edl.tracks.length+' faixas',project.edl&&project.edl.sample_rate/1000+' kHz',Math.round(project.info.duration_sec/60)+' min'].filter(Boolean).join(' · ')}</footer>}
      </div></div></div>
    </div>
  </dialog>
}
