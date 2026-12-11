import {useEffect,useState,useRef} from 'react'
import {useStudio} from './stores/studioStore'

export function DirectorStage({title,waiting,local}:{title:string;waiting?:boolean;local:()=>void}){
 const chat=useStudio(s=>s.timelineComposition?s.project?.chat:undefined)
 const prompt=useStudio(s=>s.manualPrompt)
 const [time,tick]=useState(0)
 const [copied,copy]=useState(false)
 const box=useRef<HTMLDialogElement>(null)
 useEffect(()=>{
  const el=box.current!
  el.showModal()
  const timer=setInterval(()=>tick(v=>v+1),1000)
  const guard=(e:KeyboardEvent)=>{if(e.key==='Escape'||((e.ctrlKey||e.metaKey)&&['n','o','w',',','e','r'].includes(e.key.toLowerCase()))||e.key==='F5'){e.preventDefault();e.stopImmediatePropagation()}}
  window.addEventListener('keydown',guard,true)
  return ()=>{el.close();clearInterval(timer);window.removeEventListener('keydown',guard,true)}
 },[])
 const log=chat?.filter(m=>m.progress_pct!=null)??[]
 const pct=Math.min(100,Math.max(0,...log.map(m=>m.progress_pct??0)))
 const stage=waiting?'Aguardando o MCP':pct>=95?'Preparando o editor':pct>=76?'Conferindo a mixagem':pct>=60?'Equilibrando os níveis':pct>=35?'Montando as camadas':pct>=15?'Escolhendo gravações':'Preparando a cena'
 return <dialog className="director-stage" ref={box} onCancel={e=>e.preventDefault()} aria-label="Diretor de som">
 <section><header><img width="60" src="/bruma.png" alt=""/><div><small>Diretor de som</small><h1 aria-live="polite">{stage}</h1></div><time>{Math.floor(time/60)}:{String(time%60).padStart(2,'0')}</time></header>
 <p>{title}</p>
 <div className="progress-glass" role="progressbar" aria-valuenow={pct} aria-label="Composição">{Array.from({length:8},(_,i)=><div key={i}><i style={{transform:'scaleX('+Math.min(1,Math.max(0,pct*.08-i))+')'}}/></div>)}</div>
 <div className="d-status"><span>{log.at(-1)?.message||'O editor abrirá automaticamente quando a composição estiver pronta.'}</span><strong>{Math.floor(pct)}%</strong></div>
 {waiting&&<div>{prompt&&<><textarea readOnly value={prompt}/><button onClick={async()=>{await navigator.clipboard.writeText(prompt);copy(true)}}>{copied?'Copiado':'Copiar pedido'}</button></>}<button onClick={local}>Usar motor interno</button></div>}
 <details><summary>Ver progresso</summary>{log.map((m,i)=><p key={i}>{m.message}</p>)}</details></section></dialog>
}
