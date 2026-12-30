import './encoder.css'
import {useEffect,useRef,useState} from 'react'
import {invoke} from './ipc/invoke'
import {listen} from '@tauri-apps/api/event'
import {api} from './ipc/api'
type Job={speed:number;eta:number;id:string;title:string;folder:string;formats:string;percent:number;status:string;message:string;chapters?:string;retry:boolean}
type Snapshot={jobs:Job[];paused:boolean;max_threads:number;cores:number}
const waiting=(j:Job)=>['Na fila','Exportando','Cancelando'].includes(j.status)
export function openEncoder(){
  void invoke('open_encoder').catch(e=>window.alert(String(e)))
}
export function EncoderButton({glass=false}={}){
 const [summary,setSummary]=useState('')
 useEffect(()=>{
   // Chega como ' · 1 · 15%': o ponto inicial só serve ao lado de um texto.
   const receive=(e:Event)=>setSummary((e as CustomEvent<string>).detail.replace(/^[\s·]+/,''))
   window.addEventListener('bruma-summary',receive)
   return ()=>window.removeEventListener('bruma-summary',receive)
 },[])
 if(glass)return <button onClick={openEncoder} className={"glass-icon-btn"+(summary?" has-queue":"")} id="btn-queue" title={"Fila de renderização"+(summary&&": "+summary)} aria-label={"Fila"+(summary&&": "+summary)}>
          <svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.65" strokeLinecap="round" strokeLinejoin="round"><path d="M8 6h13M8 12h13M8 18h13M3 6h.01M3 12h.01M3 18h.01"/></svg>
          {summary&&<b className="q18">{summary}</b>}
        </button>
 return <button onClick={openEncoder}>Fila{summary&&<b className="q18">{summary}</b>}</button>
}
export function Encoder(){
 useEffect(()=>{
   let live=true,timer=0
   // O Encoder é outro processo e não manda eventos ao Studio: fila vazia ou janela escondida, consulta devagar.
   async function poll(){
     let label=''
     try{
       label=await invoke<string>('queue_summary')
       if(live)window.dispatchEvent(new CustomEvent('bruma-summary',{detail:label}))
     }catch{/* tenta de novo na próxima volta */}
     finally{if(live)timer=window.setTimeout(poll,label&&!document.hidden?1800:5000)}
   }
   void poll()
   return ()=>{live=false;clearTimeout(timer)}
 },[])
 return null
}

function duration(value:number){
 const sec=Math.ceil(value)
 return [Math.floor(sec/3600),Math.floor(sec/60)%60,sec%60].map(x=>String(x).padStart(2,'0')).join(':')
}
const LEVELS=[['Econômico · 50% da CPU',.5],['Equilibrado · 75% da CPU',.75],['Máximo · 100% da CPU',1]] as const
const threads=(cores:number,share:number)=>Math.max(1,Math.round(cores*share))
function chime(){
 const audio=new AudioContext(),now=audio.currentTime
 ;[523.25,783.99].forEach((hz,i)=>{
   const tone=audio.createOscillator(),gain=audio.createGain(),at=now+i*.22
   tone.frequency.value=hz
   gain.gain.setValueAtTime(0,at);gain.gain.linearRampToValueAtTime(.08,at+.03);gain.gain.exponentialRampToValueAtTime(.0001,at+1.3)
   tone.connect(gain).connect(audio.destination);tone.start(at);tone.stop(at+1.35)
   if(i)tone.onended=()=>void audio.close()
 })
}
const SOUND='bruma-encoder-sound'
export function EncoderWindow(){
 const [state,setState]=useState<Snapshot>({jobs:[],paused:false,max_threads:1,cores:1})
 const {jobs,paused}=state
 const [error,setError]=useState('')
 const [copied,setCopied]=useState('')
 const [sound,setSound]=useState(()=>localStorage.getItem(SOUND)==='1')
 const running=useRef(new Set<string>())
 useEffect(()=>{
   document.title='Bruma Encoder'
   let live=true
   function show(next:Snapshot){
     if(!live)return
     if(next.jobs.some(j=>j.status==='Concluído'&&running.current.has(j.id))&&localStorage.getItem(SOUND)==='1')chime()
     running.current=new Set(next.jobs.filter(waiting).map(j=>j.id))
     setState(next)
   }
   const refresh=()=>invoke<Snapshot>('encoder_jobs').then(show).catch(e=>{if(live)setError(String(e))})
   const off=listen<Snapshot>('encoder-jobs-updated',e=>show(e.payload))
   off.then(refresh,refresh)
   const timer=window.setInterval(()=>{if(!running.current.size)void refresh()},5000)
   return ()=>{live=false;clearInterval(timer);void off.then(stop=>stop(),()=>{})}
 },[])
 const fail=(e:unknown)=>setError(String(e))
 const run=(command:string,args?:Record<string,unknown>)=>void invoke(command,args).catch(fail)
 const active=jobs.filter(waiting)
 const prior=jobs.filter(j=>!waiting(j)).reverse()
 const queued=active.filter(j=>j.status==='Na fila')
 const level=LEVELS.find(([,share])=>threads(state.cores,share)>=state.max_threads)??LEVELS[2]
 return <div className="encode17">
   <header><img src="/bruma.png" width="46" height="46" alt=""/><div><h1>Bruma Encoder</h1><small>Fila de exportação</small></div>
   <button onClick={()=>invoke('minimize_encoder').catch(fail)}>Minimizar</button></header>
   <main>
    {error&&<p role="alert">{error} <button onClick={()=>setError('')}>Fechar</button></p>}
    <div className="queue-bar" role="group" aria-label="Controles da fila">
     <button aria-pressed={paused} onClick={()=>run('encoder_set_paused',{paused:!paused})}>{paused?'Retomar fila':'Pausar fila'}</button>
     <button disabled={!jobs.some(j=>j.status==='Concluído')} onClick={()=>run('encoder_clear_history')}>Limpar concluídos</button>
     <label>Desempenho <select value={level[1]} onChange={e=>run('encoder_set_max_threads',{n:threads(state.cores,+e.target.value)})}>
      {LEVELS.map(([name,share])=><option key={share} value={share}>{name}</option>)}</select></label>
     <label><input type="checkbox" checked={sound} onChange={e=>{const on=e.target.checked;localStorage.setItem(SOUND,on?'1':'0');setSound(on);if(on)chime()}}/> Som ao concluir</label>
    </div>
    {paused&&<p role="status">Fila pausada. {active.length>queued.length?'A exportação atual vai até o fim; a próxima espera.':'Nada começa até você retomar.'}</p>}
    <h2>{active.length?paused&&active.length===queued.length?'Fila pausada':'Em andamento':'Fila livre'} <span>{active.length}</span></h2>
    <p>{active.length?'Você pode fechar o Studio. Fechar esta janela durante a exportação minimiza o Encoder.':'No Bruma Studio, abra Exportar e escolha Enviar ao Encoder.'}</p>
    {[active,prior].map((list,i)=><section key={i}>
      {!!i&&!!list.length&&<h2>Histórico <span>{prior.length}</span></h2>}
      {list.map(j=><article key={j.id} data-state={j.status}>
       <div><b>{j.title}</b><small>{j.formats}</small></div>
       <div><strong>{j.status}</strong>{waiting(j)&&<strong>{Math.floor(j.percent)}%</strong>}</div>
       {waiting(j)&&<progress aria-label={j.title} value={j.percent} max={100}/>}
       <div><p>{j.message}</p>{waiting(j)&&j.eta>0&&<small>Restam cerca de {duration(j.eta)}</small>}</div>
       <footer><small title={j.folder}>{j.folder}</small>
       {j.status==='Na fila'&&queued.length>1&&<>
        <button disabled={queued[0]===j} aria-label={`Subir ${j.title} na fila`} onClick={()=>run('encoder_move',{id:j.id,direction:-1})}>Subir</button>
        <button disabled={queued[queued.length-1]===j} aria-label={`Descer ${j.title} na fila`} onClick={()=>run('encoder_move',{id:j.id,direction:1})}>Descer</button></>}
       {j.retry&&<button onClick={()=>run('encoder_retry',{id:j.id})}>Reenviar</button>}
       {waiting(j)&&<button disabled={j.status==='Cancelando'} onClick={()=>run('encoder_cancel',{id:j.id})}>Cancelar</button>}
       {j.chapters&&<button onClick={()=>navigator.clipboard.writeText(j.chapters!).then(()=>setCopied(j.id)).catch(fail)}>{copied===j.id?'Copiado':'Copiar capítulos YouTube'}</button>}
       <button onClick={()=>api.openPath(j.folder).catch(fail)}>Abrir pasta</button></footer>
      </article>)}
    </section>)}
   </main>
 </div>
}
