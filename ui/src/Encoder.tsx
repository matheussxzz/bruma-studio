import {useEffect,useState} from 'react'
import {invoke} from '@tauri-apps/api/core'
import {api} from './ipc/api'
type Job={id:number;title:string;folder:string;formats:string;percent:number;status:string;message:string;chapters?:string}
const waiting=(j:Job)=>['Na fila','Exportando','Cancelando'].includes(j.status)
export function openEncoder(){
  window.dispatchEvent(new Event('bruma-encoder'))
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
 const [jobs,setJobs]=useState<Job[]>([])
 const [open,setOpen]=useState(false)
 const [error,setError]=useState('')
 const [copied,setCopied]=useState(-1)
 useEffect(()=>{
   if(!open)return
   const close=(event:KeyboardEvent)=>{
     if(event.key!=='Escape'||event.defaultPrevented)return
     event.preventDefault()
     setOpen(false)
   }
   window.addEventListener('keydown',close)
   return ()=>window.removeEventListener('keydown',close)
 },[open])
 useEffect(()=>{
   let live=true
   let timer=0
   async function poll(){
     try{
       const rows=await invoke<Job[]>('encoder_jobs')
       if(!live)return
       if(open)setJobs(rows)
       const active=rows.filter(waiting)
       const label=active.length?' · '+active.length+' · '+Math.floor(active[0].percent)+'%':''
       window.dispatchEvent(new CustomEvent('bruma-summary',{detail:label}))
     }catch(e){if(live&&open)setError(String(e))}
     finally{if(live)timer=window.setTimeout(poll,open?500:1100)}
   }
   const show=()=>setOpen(true)
   window.addEventListener('bruma-encoder',show)
   void poll()
   return ()=>{live=false;clearTimeout(timer);window.removeEventListener('bruma-encoder',show)}
 },[open])
 if(!open)return null
 return <section className="encoder" aria-label="Fila de exportação">
 <header><img src="/bruma.png" width="42" alt=""/><h2>Bruma Encoder</h2><button onClick={()=>setOpen(false)}>Voltar</button></header>
 <main><h3>Fila de exportação</h3>
 {jobs.some(waiting)&&<p>Mantenha o Bruma aberto. Você pode voltar ao editor ou criar outro projeto.</p>}
 {!jobs.length&&<p>No editor, escolha Exportar e depois Enviar à fila.</p>}
 {error&&<p role="alert">{error}</p>}
 {jobs.map(j=><article key={j.id}>
 <header><strong>{j.title}</strong><span>{j.formats}</span><b>{j.status} {waiting(j)?Math.floor(j.percent)+'%':''}</b></header>
 <progress value={j.percent} max="100"/>
 <p>{j.message}</p>
 <small>{j.folder}</small>
 <footer>{waiting(j)&&<button disabled={j.status==='Cancelando'} onClick={()=>invoke('encoder_cancel',{id:j.id}).catch(e=>setError(String(e)))}>Cancelar</button>}
 {j.chapters&&<button onClick={()=>navigator.clipboard.writeText(j.chapters!).then(()=>setCopied(j.id)).catch(e=>setError(String(e)))}>{copied===j.id?'Copiado':'Copiar capítulos'}</button>}
 <button onClick={()=>api.openPath(j.folder).catch(e=>setError(String(e)))}>Abrir pasta</button></footer>
 </article>)}</main></section>
}
