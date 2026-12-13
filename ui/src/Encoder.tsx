import './encoder.css'
import {useEffect,useState} from 'react'
import {invoke} from '@tauri-apps/api/core'
import {api} from './ipc/api'
type Job={speed:number;eta:number;id:string;title:string;folder:string;formats:string;percent:number;status:string;message:string;chapters?:string}
const waiting=(j:Job)=>['Na fila','Exportando','Cancelando'].includes(j.status)
export function openEncoder(){
  void invoke('open_encoder').catch(e=>window.alert(String(e)))
}
export function EncoderButton({glass=false}={}){
 const [summary,setSummary]=useState('')
 useEffect(()=>{
   const receive=(e:Event)=>setSummary((e as CustomEvent<string>).detail)
   window.addEventListener('bruma-summary',receive)
   return ()=>window.removeEventListener('bruma-summary',receive)
 },[])
 if(glass)return <button onClick={openEncoder} className="glass-icon-btn" id="btn-queue" title="Fila de renderização" aria-label="Fila">
          <svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.65" strokeLinecap="round" strokeLinejoin="round"><path d="M8 6h13M8 12h13M8 18h13M3 6h.01M3 12h.01M3 18h.01"/></svg>
          {summary&&<b className="q18">{summary}</b>}
        </button>
 return <button onClick={openEncoder}>Fila{summary&&<b className="q18">{summary}</b>}</button>
}
export function Encoder(){
 useEffect(()=>{
   let live=true,timer=0
   async function poll(){
     try{
       const label=await invoke<string>('queue_summary')
       if(live)window.dispatchEvent(new CustomEvent('bruma-summary',{detail:label}))
     }finally{if(live)timer=window.setTimeout(poll,1800)}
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
export function EncoderWindow(){
 const [jobs,setJobs]=useState<Job[]>([])
 const [error,setError]=useState('')
 const [copied,setCopied]=useState('')
 useEffect(()=>{
   document.title='Bruma Encoder'
   let live=true,timer=0
   async function refresh(){
     try{
       const next=await invoke<Job[]>('encoder_jobs')
       if(live)setJobs(next)
     }catch(e){if(live)setError(String(e))}
     finally{if(live)timer=window.setTimeout(refresh,500)}
   }
   void refresh()
   return ()=>{live=false;clearTimeout(timer)}
 },[])
 const active=jobs.filter(waiting)
 const prior=jobs.filter(j=>!waiting(j)).reverse()
 const fail=(e:unknown)=>setError(String(e))
 return <div className="encode17">
   <header><img src="/bruma.png" width="46" height="46" alt=""/><div><h1>Bruma Encoder</h1><small>Fila de exportação</small></div>
   <button onClick={()=>invoke('minimize_encoder').catch(fail)}>Minimizar</button></header>
   <main>
    {error&&<p role="alert">{error} <button onClick={()=>setError('')}>Fechar</button></p>}
    <h2>{active.length?'Em andamento':'Fila livre'} <span>{active.length}</span></h2>
    <p>{active.length?'Você pode fechar o Studio. Fechar esta janela durante a exportação minimiza o Encoder.':'No Bruma Studio, abra Exportar e escolha Enviar ao Encoder.'}</p>
    {[active,prior].map((list,i)=><section key={i}>
      {!!i&&!!list.length&&<h2>Histórico <span>{prior.length}</span></h2>}
      {list.map(j=><article key={j.id} data-state={j.status}>
       <div><b>{j.title}</b><small>{j.formats}</small></div>
       <div><strong>{j.status}</strong>{waiting(j)&&<strong>{Math.floor(j.percent)}%</strong>}</div>
       {waiting(j)&&<progress aria-label={j.title} value={j.percent} max={100}/>}
       <div><p>{j.message}</p>{j.eta>0&&j.speed>0&&<small>Restam cerca de {duration(j.eta)}</small>}</div>
       <footer><small title={j.folder}>{j.folder}</small>
       {waiting(j)&&<button disabled={j.status==='Cancelando'} onClick={()=>invoke('encoder_cancel',{id:j.id}).catch(fail)}>Cancelar</button>}
       {j.chapters&&<button onClick={()=>navigator.clipboard.writeText(j.chapters!).then(()=>setCopied(j.id)).catch(fail)}>{copied===j.id?'Copiado':'Copiar capítulos'}</button>}
       <button onClick={()=>api.openPath(j.folder).catch(fail)}>Abrir pasta</button></footer>
      </article>)}
    </section>)}
   </main>
 </div>
}
