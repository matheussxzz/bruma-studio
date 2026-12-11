import {useRef,useState,useEffect} from 'react'
import {useStudio} from './stores/studioStore'
import {TimelineStage} from './components/timeline/TimelineStage'
import {RightDock} from './components/ai-dock/RightDock'
import {FileMenu,fileNewEvent} from './components/home/FileMenu'
import {Icon} from './components/apple/Icon'
import './components/intake/rainStudio.css'
import './components/intake/pvEdit.css'
import './desk.css'

type Props={home:()=>void;toggle:()=>void;stop:()=>void;seek:(n:number)=>void;scrub:(n:number,phase:'start'|'move'|'end')=>void}
export default function Desk({home,toggle,stop,seek,scrub}:Props){
 const s=useStudio(), edl=s.project?.edl, [note,M]=useState(''),[busy,B]=useState(false),[dock,P]=useState(false)
 const layer=useRef<HTMLDialogElement>(null),end=useRef<number|null>(null)
 useEffect(()=>{if(end.current!==null&&s.playheadSec>=end.current){end.current=null;stop()}},[s.playheadSec,stop])
 useEffect(()=>{function fresh(){home();setTimeout(()=>window.dispatchEvent(new Event(fileNewEvent)),150)}
 window.addEventListener(fileNewEvent,fresh);return()=>window.removeEventListener(fileNewEvent,fresh)},[home])
 async function job(fn:()=>Promise<unknown>,msg=''){M('');B(true);try{await fn();M(msg)}catch(e){M(String(e))}finally{B(false)}}
 async function improve(){
 if(!edl)return
 const copy=structuredClone(edl)
 for(const t of copy.tracks){
 const d=t.dsp_chain??={}
 d.bypass_all=false; d.de_clicker_enabled=true
 d.highpass_hz=Math.max(d.highpass_hz??0,t.role==='base_ambience'?28:22)
 d.anti_hiss_air_shelf_db=Math.min(d.anti_hiss_air_shelf_db??0,-1.5)
 d.de_harsh_band_hz??=3600;d.de_harsh_cut_db=Math.min(d.de_harsh_cut_db??0,-1.2)
 }
 await s.commitEdl(copy)
 }
 const audition=(a:number,b:number)=>{end.current=b;seek(a)}
 return <div className={"desk rain-studio rain-theme-"+document.documentElement.dataset.mode}>
 <header><button onClick={home}><Icon name="back"/>Início</button><FileMenu/><strong>{s.project?.info.title}</strong>
 <button title="Desfazer" onClick={()=>job(s.undoEdl)}><Icon name="undo"/></button>
 <button title="Refazer" onClick={()=>job(s.redoEdl)}><span style={{transform:'scaleX(-1)'}}><Icon name="undo"/></span></button>
 <button onClick={()=>s.setSettingsOpen(true)} aria-label="Ajustes"><Icon name="settings"/></button>
 <button className="blue" disabled={!edl||busy} onClick={()=>s.setExportOpen(true)}>Exportar <Icon name="export"/></button></header>
 {edl?<><header className="tools">
 <button disabled={busy} title="Reduz cliques, graves residuais, chiado e aspereza em todas as faixas" onClick={()=>job(improve,'Limpeza aplicada às faixas. Para comparar, use Desfazer e Refazer.')}> <Icon name="wand"/>Limpar som</button>
 <button disabled={busy||!!s.agentBusy} onClick={()=>job(()=>s.runAgent('nivelador'),'Níveis revistos pelo Nivelador.')}>{s.agentBusy==='nivelador'?'Medindo…':'Nivelar'}</button>
 <button disabled={busy||s.variationBusy} onClick={()=>job(async()=>{stop();await s.newVariation()})}><Icon name="shuffle"/>Nova variação</button>
 <div style={{flex:1}}/><button onClick={()=>P(!dock)} aria-pressed={dock}>{dock?"Ocultar inspetor":"Inspetor"}</button></header>
 {note&&<button className="notice" onClick={()=>M('')}>{note}　×</button>}
 <div className="work"><TimelineStage onSeekPlay={seek} onScrub={scrub} onAuditionJoin={audition} onAddLayer={()=>layer.current?.showModal()} addLayerDisabled={busy} theme={document.documentElement.dataset.mode}/>
 {dock&&<div className="inspect"><nav>{(['inspector','chat','team','report'] as const).map((k,i)=><button key={k} aria-pressed={s.dockTab===k} onClick={()=>s.setDockTab(k)}>{['Manual','Diretor','Equipe','Relatório'][i]}</button>)}</nav><RightDock embeddedInSidebar onJumpAndPlay={seek} onAuditionJoin={audition}/></div>}</div>
 <footer className="deck">
 <div><b>{new Date(s.playheadSec*1000).toISOString().slice(11,23)}</b><small>{edl.tracks.length} faixas · {edl.sample_rate/1000} kHz</small></div>
 <div className="transport"> <button onClick={()=>{end.current=null;stop();s.setPlayhead(0)}} aria-label="Voltar ao início"><Icon name="rewind"/></button>
 <button className="blue" onClick={()=>{end.current=null;toggle()}}>{s.isBufferingPreview?'Preparando…':s.isPlaying?'Pausar':'▶  Tocar'}</button>

 <button title="Parar" onClick={()=>{end.current=null;stop()}}>■</button>
 <button title="Voltar 10 segundos" onClick={()=>{stop();s.setPlayhead(Math.max(0,s.playheadSec-10))}}>−10 s</button>
 <button title="Avançar 10 segundos" onClick={()=>{stop();s.setPlayhead(Math.min(edl.total_duration_sec,s.playheadSec+10))}}>+10 s</button></div>
 <div className="master"><span>{s.liveMeter.momentaryLufs!=null?s.liveMeter.momentaryLufs.toFixed(1)+' LUFS':'Alvo '+edl.target_lufs+' LUFS'}</span><meter min={-60} max={0} value={s.liveMeter.momentaryLufs??-60} aria-label="Volume instantâneo"/></div>
 </footer>
 </>:<article><h2>{s.composing?'Compondo a paisagem sonora…':'Projeto sem mixagem'}</h2><p>{s.timelineCompositionError||s.project?.chat.at(-1)?.message}</p>
 {!s.composing&&<button onClick={()=>job(s.composeWithInternalEngine)}>Compor localmente</button>}{note}</article>}
 <dialog ref={layer}><form onSubmit={e=>{e.preventDefault();const f=new FormData(e.currentTarget);layer.current?.close();void job(()=>s.addRequestedLayer(String(f.get('name')),String(f.get('desc'))))}}>
 <h2>Adicionar camada</h2><input name="name" required placeholder="Ex. vento"/><input name="desc" placeholder="Como deve soar?"/><button className="blue">Adicionar</button><button type="button" onClick={()=>layer.current?.close()}>Cancelar</button></form></dialog></div>
}
