import {version} from '../package.json'
import {Capsule,StartMenu,Synth,WindowDots,importSound} from './Glass'
import {EncoderButton} from "./Encoder"
import {Mixer} from "./Multi"
import {useCallback,useRef,useState,useEffect} from 'react'
import {LayerIdeas} from './LayerIdeas'
import {useStudio} from './stores/studioStore'
import {TimelineStage} from './components/timeline/TimelineStage'
import {RightDock} from './components/ai-dock/RightDock'
import {FileMenu,fileNewEvent} from './components/home/FileMenu'
import {api,isTauri} from './ipc/api'
import {DOCK_TABS,DOCK_LABELS,isTyping} from './deskKeys'
import {mountSky} from './wallpaper'
import {applyTheme} from './theme'
import './components/intake/rainStudio.css'
import './components/intake/pvEdit.css'
import './desk.css'
import './Liquid.css'
import './Tahoe.css'
import './Studio.css'

type Span={start:number;end:number;repeat:boolean}
type Props={home:()=>void;toggle:()=>void;stop:()=>void;seek:(n:number)=>void;scrub:(n:number,phase:'start'|'move'|'end')=>void}
export default function Desk({home,toggle,stop,seek,scrub}:Props){
 useEffect(()=>{
 const root=document.getElementById('studio19')!
 function fill(input:HTMLInputElement){input.style.setProperty('--val',((+input.value-Number(input.min))/(Number(input.max)-Number(input.min))*100)+'%')}
 const sync=(e:Event)=>{if(e.target instanceof HTMLInputElement&&e.target.type==='range')fill(e.target)}
 const observe=new MutationObserver(entries=>{for(const e of entries){
 if(e.target instanceof HTMLInputElement&&e.target.type==='range')fill(e.target)
 for(const el of e.addedNodes)if(el instanceof HTMLElement){
 if(el instanceof HTMLInputElement&&el.type==='range')fill(el)
 el.querySelectorAll<HTMLInputElement>('input.apple-slider').forEach(fill)
 }
 }})
 root.querySelectorAll<HTMLInputElement>('input.apple-slider').forEach(fill)
 observe.observe(root,{subtree:true,childList:true,attributes:true,attributeFilter:['value']})
 root.addEventListener('input',sync)
 return()=>{observe.disconnect();root.removeEventListener('input',sync)}
 },[])
 const [speed,setSpeed]=useState(1)
 const [mix,setMix]=useState(false)
 const s=useStudio(), edl=s.project?.edl, [note,N]=useState(''),[busy,B]=useState(false),[dock,P]=useState(false)
 const [adding,setAdding]=useState(false)
 const layer=useRef<HTMLDialogElement>(null),end=useRef<Span|null>(null)
 const range=useTools(t=>t.range),loop=useTools(t=>t.loop),help=useTools(t=>t.help)
 const clip=edl?.tracks.find(t=>t.id===s.selectedTrackId)?.segments.find(c=>c.segment_id===s.selectedSegmentId)
 const from=range?.start??clip?.timeline_start_sec,to=range?.end??(clip&&clipEnd(clip))
 const looped=useRef<Span|null>(null)
 looped.current=loop&&from!==undefined&&to!==undefined?{start:from,end:to,repeat:true}:null
 // O motor repete ou para sozinho no fim do trecho; sem ele (prévia no navegador), a agulha faz isso.
 const listen=useCallback((span:Span|null)=>{end.current=span;void api.nativeSpan(span??looped.current).catch(()=>{})},[])
 useEffect(()=>{if(!end.current)listen(null)},[loop,from,to,listen])
 useEffect(()=>()=>{void api.nativeSpan(null).catch(()=>{})},[])
 useEffect(()=>{
  const span=end.current??looped.current
  if(!span||!s.isPlaying||s.playheadSec<span.end||s.playheadSec>span.end+1)return
  if(!span.repeat){listen(null);stop()}
  else if(!isTauri())scrub(span.start,'end')
 },[s.playheadSec,s.isPlaying,stop,scrub,listen])
 useEffect(()=>{
  if(!s.isPlaying&&!s.isBufferingPreview){if(end.current)listen(null);setSpeed(n=>Math.abs(n)<=4?1:n)}
  const span=!end.current&&looped.current,at=useStudio.getState().playheadSec
  if(s.isPlaying&&span&&(at<span.start-.05||at>=span.end))scrub(span.start,'end')
 },[s.isPlaying,s.isBufferingPreview,loop,listen,scrub])
 useEffect(()=>{function fresh(){home();setTimeout(()=>window.dispatchEvent(new Event(fileNewEvent)),150)}
 window.addEventListener(fileNewEvent,fresh);return()=>window.removeEventListener(fileNewEvent,fresh)},[home])
 // Dentro do diálogo o erro aparece nele; fora, no canto.
 const M=useCallback((text:string)=>{N(text);if(!text)clearToastErrors();else if(!layer.current?.open)toast(text,{error:true})},[])
 async function job(fn:()=>Promise<unknown>,msg=''){M('');B(true);try{await fn();if(msg)toast(msg)}catch(e){M(String(e))}finally{B(false)}}
 const level=()=>job(async()=>{const text=await s.runAgent('nivelador');if(text)toast(text,{sticky:true})})
 const leveling=s.agentBusy==='nivelador'
 async function improve(){
 if(!edl)return
 const clean=cleanSound(edl)
 if(clean.changed)await s.commitEdl(clean.edl)
 toast((clean.changed?'Limpeza aplicada':'O som já estava limpo')+'\n'+clean.report,{sticky:true,...(clean.changed&&{action:{label:'Desfazer',run:()=>void job(s.undoEdl)}})})
 }
 const jump=(time:number)=>{if(end.current)listen(null);if(s.isPlaying)scrub(time,'end');else s.setPlayhead(time)}
 const by=(n:number)=>()=>jump(Math.max(0,Math.min(total,useStudio.getState().playheadSec+n)))
 const tab=(name:typeof DOCK_TABS[number])=>()=>{s.setDockTab(name);P(true)}
 // J e L: a primeira vez toca, as seguintes dobram até 4×.
 const shuttle=(way:1|-1)=>()=>{
  if(!s.isPlaying&&!s.isBufferingPreview){setSpeed(way);toggle();return}
  setSpeed(n=>n*way>0?way*Math.min(4,Math.abs(n)*2):way)
 }
 const moves:Partial<Record<Action,()=>void>>={
  start:()=>jump(0),end:()=>jump(total),back:by(-10),forward:by(10),backMinute:by(-60),forwardMinute:by(60),
  shuttleBack:shuttle(-1),shuttleForward:shuttle(1),shuttleStop:()=>{setSpeed(1);if(s.isPlaying||s.isBufferingPreview)stop()},
  playSelection:()=>{listen(null);seek(from??useStudio.getState().playheadSec)},
  loop:()=>{if(loop||from!==undefined)setTools({loop:!loop});else toast('Marque um intervalo na régua ou selecione um clipe para repetir.')},
  previousMark:()=>jump(nextMark(edl!,useStudio.getState().playheadSec,-1)),nextMark:()=>jump(nextMark(edl!,useStudio.getState().playheadSec,1)),
  tabDirector:tab('chat'),tabInspector:tab('inspector'),tabReport:tab('report'),tabTeam:tab('team'),help:()=>setTools({help:true}),
 }
 // Lido pelo atalho sem refazer o ouvinte a cada quadro da agulha.
 const keys=useRef((_:KeyboardEvent)=>{})
 keys.current=e=>{
  const el=e.target as HTMLElement|null, action=edl&&actionFor(e), run=action&&moves[action]
  if(!run||isTyping(el)||el?.closest?.('[role=menu]')||s.exportOpen||s.settingsOpen||document.querySelector('.encoder,dialog[open],.compose-page,.pv-ctx'))return
  // Antes dos controles: a seta anda a agulha sem mexer no deslizante que ficou com o foco.
  e.preventDefault();e.stopPropagation()
  if(!e.repeat||/^(back|forward)/.test(action!))run()
 }
 useEffect(()=>{const press=(e:KeyboardEvent)=>keys.current(e);window.addEventListener('keydown',press,true);return()=>window.removeEventListener('keydown',press,true)},[])
 const audition=(start:number,end:number,repeat=false)=>{listen({start,end,repeat});seek(start)}

 const [mode,setMode]=useState(document.documentElement.dataset.mode)
 useEffect(()=>{const theme=()=>setMode(document.documentElement.dataset.mode);window.addEventListener('resize',theme);const endSky=mountSky();return()=>{window.removeEventListener('resize',theme);endSky();void api.nativeVolume(1)}},[])
 const [vol,V]=useState(100),[mute,U]=useState(false)
 function volume(v:number,m:boolean){V(v);U(m);void api.nativeVolume(m?0:v/100).catch(e=>M(String(e)))}
 const total=edl?.total_duration_sec||1
 // A leitura rápida percorre trechos, sem alterar o tom ou a duração exportada.
 useEffect(()=>{
   if(speed===1||!s.isPlaying)return
   let last=performance.now()
   const id=window.setInterval(()=>{
     const now=performance.now(), st=useStudio.getState()
     const pos=st.playheadSec+(speed-1)*Math.min(200,now-last)/1000
     last=now
     if(!st.isPlaying||document.querySelector('.timeline-playhead span'))return
     if(pos>=total){stop();st.setPlayhead(total);setSpeed(1)}
     else if(pos<=0){stop();st.setPlayhead(0);setSpeed(1)}
     else scrub(pos,'end')
   },100)
   return()=>window.clearInterval(id)
 },[s.isPlaying,speed,scrub,total,stop])
 const zoom=Math.max(1,total/Math.max(.01,(s.viewEndSec||total)-s.viewStartSec))
 function magnify(z:number){const width=total/Math.max(1,Math.min(8,z)),start=Math.max(0,Math.min(total-width,s.playheadSec-width/2));s.setViewport(start,start+width)}
 const peak=(v:number)=>({transform:'scaleX('+Math.min(1,Math.max(0,1+Math.log10(Math.max(.0001,v))/3)).toFixed(4)+')'})
 return <div id="studio19" className="tahoe" data-theme={mode}><canvas id="wallpaper-canvas" aria-hidden="true"/><div className="app-shell">
    <header className="top-header glass-panel">
      <div className="header-left">
        <WindowDots/><div className="brand-mark">
          <div className="brand-icon" aria-hidden="true">
            <svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.9" strokeLinecap="round" strokeLinejoin="round">
              <path d="M12 2.7C8.4 7.3 6 10.6 6 14a6 6 0 0 0 12 0c0-3.4-2.4-6.7-6-11.3Z"/>
              <path d="M9.5 14.8c.4 1.3 1.5 2.2 2.9 2.2"/>
            </svg>
          </div>
          <span className="brand-name">Bruma Studio</span>
          <span className="brand-ver">{version.split(".").slice(0,2).join(".")}</span>
        </div>

        <StartMenu home={home} stop={stop}/><FileMenu/></div><Capsule message={M}/><div className="header-right"><Creative seek={seek}/>
        <div className="glass-group" role="group" aria-label="Histórico">
          <button id="btn-undo" onClick={()=>job(s.undoEdl)} title="Desfazer (Ctrl/Cmd+Z)" aria-label="Desfazer">
            <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.65" strokeLinecap="round" strokeLinejoin="round"><path d="M9 14 4 9l5-5"/><path d="M4 9h10.5a5.5 5.5 0 0 1 0 11H11"/></svg>
          </button>
          <button id="btn-redo" onClick={()=>job(s.redoEdl)} title="Refazer (Ctrl+Y ou Ctrl+Shift+Z)" aria-label="Refazer">
            <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.65" strokeLinecap="round" strokeLinejoin="round"><path d="m15 14 5-5-5-5"/><path d="M20 9H9.5a5.5 5.5 0 0 0 0 11H13"/></svg>
          </button>
        </div>

        <button className="glass-icon-btn" id="btn-theme" onClick={()=>applyTheme(mode==='dark'?'light':'dark')} title="Alternar modo Escuro / Claro" aria-label="Alternar tema">
          <svg id="icon-theme" width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.65" strokeLinecap="round" strokeLinejoin="round"><circle cx="12" cy="12" r="4"/><path d="M12 2v2m0 16v2M4.93 4.93l1.41 1.41m11.32 11.32 1.41 1.41M2 12h2m16 0h2M6.34 17.66l-1.41 1.41M19.07 4.93l-1.41 1.41"/></svg>
        </button>

        <button className="glass-icon-btn" id="btn-settings" onClick={()=>s.setSettingsOpen(true)} title="Ajustes visuais e do vidro" aria-label="Ajustes">
          <svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.65" strokeLinecap="round" strokeLinejoin="round"><circle cx="12" cy="12" r="3"/><path d="M19.4 15a1.65 1.65 0 0 0 .33 1.82l.06.06a2 2 0 1 1-2.83 2.83l-.06-.06a1.65 1.65 0 0 0-1.82-.33 1.65 1.65 0 0 0-1 1.51V21a2 2 0 1 1-4 0v-.09A1.65 1.65 0 0 0 9 19.4a1.65 1.65 0 0 0-1.82.33l-.06.06a2 2 0 1 1-2.83-2.83l.06-.06a1.65 1.65 0 0 0 .33-1.82 1.65 1.65 0 0 0-1.51-1H3a2 2 0 1 1 0-4h.09A1.65 1.65 0 0 0 4.6 9a1.65 1.65 0 0 0-.33-1.82l-.06-.06a2 2 0 1 1 2.83-2.83l.06.06a1.65 1.65 0 0 0 1.82.33H9a1.65 1.65 0 0 0 1-1.51V3a2 2 0 1 1 4 0v.09a1.65 1.65 0 0 0 1 1.51 1.65 1.65 0 0 0 1.82-.33l.06-.06a2 2 0 1 1 2.83 2.83l-.06.06a1.65 1.65 0 0 0-.33 1.82V9c.26.6.85 1 1.51 1H21a2 2 0 1 1 0 4h-.09c-.66 0-1.25.4-1.51 1Z"/></svg>
        </button>

        <EncoderButton glass/>

        <button className="cta-export" id="btn-export" onClick={()=>s.setExportOpen(true)} disabled={busy||!edl||s.variationBusy||!!s.agentBusy}>
          <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.9" strokeLinecap="round" strokeLinejoin="round"><path d="M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4"/><polyline points="17 8 12 3 7 8"/><line x1="12" y1="3" x2="12" y2="15"/></svg>
          Exportar
        </button>
      </div>
    </header>

    
    <nav className="sub-toolbar glass-panel" aria-label="Ferramentas do estúdio">
      <div className="toolbar-left">
        <div className={mix?"segmented is-mixer":"segmented"} id="view-segmented" role="tablist">
          <div className="segmented-indicator" aria-hidden="true"></div>
          <button role="tab" id="tab-editor" onClick={()=>setMix(false)} className={mix?"":"active"} aria-selected={!mix}>Editor</button>
          <button role="tab" id="tab-mixer" onClick={()=>setMix(true)} aria-selected={mix} className={mix?"active":""}>Mixer</button>
        </div>

        <span className="v-divider" aria-hidden="true"></span>

        <button className="glass-pill-btn" id="btn-clean" onClick={()=>job(improve)} disabled={busy||!edl||s.variationBusy||!!s.agentBusy}  title="Tira estalos, chiado e graves inúteis, sem mudar o que você ajustou à mão">
          <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.65" strokeLinecap="round" strokeLinejoin="round"><path d="m12 3-1.9 5.8a2 2 0 0 1-1.3 1.3L3 12l5.8 1.9a2 2 0 0 1 1.3 1.3L12 21l1.9-5.8a2 2 0 0 1 1.3-1.3L21 12l-5.8-1.9a2 2 0 0 1-1.3-1.3Z"/></svg>
          Limpar som
        </button>

        <button className="glass-pill-btn" id="btn-level" onClick={level} aria-busy={leveling} disabled={busy||!edl||s.variationBusy||!!s.agentBusy} title="Equilibrar ganhos para o alvo da sessão">
          <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.65" strokeLinecap="round" strokeLinejoin="round"><line x1="4" y1="21" x2="4" y2="14"/><line x1="4" y1="10" x2="4" y2="3"/><line x1="12" y1="21" x2="12" y2="12"/><line x1="12" y1="8" x2="12" y2="3"/><line x1="20" y1="21" x2="20" y2="16"/><line x1="20" y1="12" x2="20" y2="3"/><line x1="2" y1="14" x2="6" y2="14"/><line x1="10" y1="8" x2="14" y2="8"/><line x1="18" y1="16" x2="22" y2="16"/></svg>
          {leveling?'Nivelando'+(s.agentProgress?.[1]?` ${s.agentProgress[0]}/${s.agentProgress[1]}`:'')+'…':'Nivelar'}
        </button>

        <button className="glass-pill-btn" id="btn-variation" onClick={()=>job(async()=>{stop();await s.newVariation()})} disabled={busy||!edl||s.variationBusy||!!s.agentBusy} title="Recompor em outra sessão com outra gravação de chuva e outra sequência de atos. O original fica como está.">
          <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.65" strokeLinecap="round" strokeLinejoin="round"><polyline points="16 3 21 3 21 8"/><line x1="4" y1="20" x2="21" y2="3"/><polyline points="21 16 21 21 16 21"/><line x1="15" y1="15" x2="21" y2="21"/><line x1="4" y1="4" x2="9" y2="9"/></svg>
          {s.variationBusy?"Criando…":"Nova variação"}
        </button>
        <KeepManual label="Manter meus ajustes"/>
      </div>

      <div className="toolbar-right">
        <div className="zoom-capsule" id="zoom-capsule" style={{display:mix?"none":undefined}}>
          <button className="mini-icon" id="btn-zoom-out" onClick={()=>magnify(zoom-.5)} title="Diminuir zoom" aria-label="Diminuir zoom">
            <svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round"><line x1="5" y1="12" x2="19" y2="12"/></svg>
          </button>
          <input type="range" className="apple-slider" id="zoom-slider" min="1" max="8" step="0.05" style={{width:94}} value={zoom} onChange={e=>magnify(+e.target.value)} aria-label="Zoom da timeline" />
          <button className="mini-icon" id="btn-zoom-in" onClick={()=>magnify(zoom+.5)} title="Aumentar zoom" aria-label="Aumentar zoom">
            <svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round"><line x1="12" y1="5" x2="12" y2="19"/><line x1="5" y1="12" x2="19" y2="12"/></svg>
          </button>
          <button className="zoom-fit-btn" id="btn-zoom-fit" onClick={()=>magnify(1)}>Ver tudo</button>
        </div>

        <button className="glass-pill-btn" id="btn-import" onClick={()=>job(async()=>{stop();await importSound()})} disabled={busy||!edl||s.variationBusy||!!s.agentBusy} aria-haspopup="true">
          <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.65" strokeLinecap="round" strokeLinejoin="round"><line x1="12" y1="5" x2="12" y2="19"/><line x1="5" y1="12" x2="19" y2="12"/></svg>
          Importar
        </button>

        <button className="glass-icon-btn" id="btn-toggle-inspector" onClick={()=>{if(!dock)s.setDockTab("inspector");P(!dock)}} aria-pressed={dock} title="Mostrar / ocultar Inspetor" aria-label="Inspetor">
          <svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.65" strokeLinecap="round" strokeLinejoin="round"><rect x="3" y="3" width="18" height="18" rx="3"/><line x1="15" y1="3" x2="15" y2="21"/></svg>
        </button>
      </div>
    </nav>
{edl?<>
<main className="workspace-wrap"><section className="main-stage glass-panel"><Toasts/>{help&&<ShortcutsDialog/>}
{leveling&&<div className="busy-strip" role="status"><progress {...(s.agentProgress?.[1]?{value:s.agentProgress[0],max:s.agentProgress[1]}:{})}/>Medindo o volume ao longo do vídeo e equilibrando as faixas…</div>}
{mix?<div className="view-pane" id="view-mixer"><Synth stop={stop}/><Mixer onError={M}/></div>:<div className="view-pane" id="view-editor"><TimelineStage key={edl.project_id} theme={document.documentElement.dataset.mode} onSeekPlay={seek} onScrub={scrub} onAuditionJoin={audition} onAddLayer={()=>{M('');setAdding(true);layer.current?.showModal()}} addLayerDisabled={busy||s.variationBusy||!!s.agentBusy}/><div className="master-strip-row">
              <div className="master-head">
                <div className="master-head-top">
                  <div>
                    <span className="master-title">Mixagem</span>
                    <span className="master-sub"> · Saída de áudio do Bruma</span>
                  </div>
                  <button className={mute?"ms-btn mute-on":"ms-btn"} id="btn-master-mute" onClick={()=>volume(vol,!mute)} title="Silenciar mixagem">M</button>
                </div>
                <div className="master-ctrl">
                  <input type="range" className="apple-slider thick" id="master-strip-slider" style={{flex:1}} min="0" max="100" value={mute?0:vol} onChange={e=>volume(+e.target.value,false)} aria-label="Volume Master" />
                  <span className="th-readout tabular" id="master-strip-val">{mute?0:vol}%</span>
                </div>
              </div>
              <div className="master-lane-summary">
                <div className="master-sum-bar" aria-hidden="true">
                  <div className="master-sum-fill" id="master-sum-l" style={peak(s.liveMeter.peakL)}></div>
                  <div className="master-sum-fill" id="master-sum-r" style={peak(s.liveMeter.peakR)}></div>
                </div>
                <span className="master-sum-lufs tabular" id="master-sum-lufs">Alvo {edl.target_lufs} LUFS</span>
              </div></div></div>}</section>{dock&&<div className="inspect glass-panel rain-studio"><nav>{DOCK_TABS.map((k,i)=><button key={k} title={'Ctrl+'+(i+1)} aria-pressed={s.dockTab===k} onClick={()=>s.setDockTab(k)}>{DOCK_LABELS[k]}</button>)}</nav><RightDock embeddedInSidebar onJumpAndPlay={seek} onAuditionJoin={audition}/></div>}</main>    <footer className="transport-dock glass-panel">
      <div className="dock-left">
        <div className="dock-tc-group">
          <span className="dock-tc tabular" id="dock-tc">{new Date(s.playheadSec*1000).toISOString().slice(11,23)}</span>
          <span className="dock-meta tabular" id="dock-meta">{plural(edl.tracks.length,'faixa','faixas')} · {edl.sample_rate/1000} kHz</span>
        </div>
        <button className={"speed-btn tabular"+(speed!==1?" fast":"")} title="Velocidade da agulha · escuta por saltos" id="btn-speed" onClick={()=>setSpeed(speed===60?300:speed===300?1:60)}>{speed}×</button>
      </div>

      <div className="dock-center" role="group" aria-label="Controles de transporte">
        <button className="transport-btn" id="btn-rewind-start" onClick={()=>jump(0)} title="Voltar ao início (Home)" aria-label="Voltar ao início">
          <svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.85" strokeLinecap="round" strokeLinejoin="round"><polygon points="19 20 9 12 19 4 19 20" fill="currentColor"/><line x1="5" y1="19" x2="5" y2="5"/></svg>
        </button>
        <button className="transport-btn tabular" id="btn-back-10" onClick={()=>jump(Math.max(0,s.playheadSec-10))} title="Voltar 10 segundos (←) · 1 minuto (Shift+←)">−10 s</button>
        <button className="play-main-btn" id="btn-play" onClick={()=>{if(end.current)listen(null);toggle()}} title="Tocar / Pausar (Espaço)" aria-pressed={s.isPlaying} aria-label={s.isPlaying?"Pausar":"Tocar"}>
          {s.isBufferingPreview?"…":s.isPlaying?"Ⅱ":<svg id="icon-play" width="18" height="18" viewBox="0 0 24 24" fill="currentColor"><polygon points="6 4 20 12 6 20 6 4"/></svg>}
        </button>
        <button className="transport-btn" id="btn-stop" onClick={()=>{listen(null);stop();s.setPlayhead(0)}} title="Parar e voltar ao início" aria-label="Parar">
          <svg width="13" height="13" viewBox="0 0 24 24" fill="currentColor"><rect x="4" y="4" width="16" height="16" rx="3"/></svg>
        </button>
        <button className="transport-btn tabular" id="btn-fwd-10" onClick={()=>jump(Math.min(total,s.playheadSec+10))} title="Avançar 10 segundos (→) · 1 minuto (Shift+→)">+10 s</button>
      </div>

      <div className="dock-right">
        <div className="dock-vol-wrap">
          <svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.65" strokeLinecap="round" strokeLinejoin="round"><polygon points="11 5 6 9 2 9 2 15 6 15 11 19 11 5"/><path d="M15.54 8.46a5 5 0 0 1 0 7.07"/><path d="M19.07 4.93a10 10 0 0 1 0 14.14"/></svg>
          <input type="range" className="apple-slider thick" id="dock-master-slider" style={{width:92}} min="0" max="100" value={mute?0:vol} onChange={e=>volume(+e.target.value,false)} aria-label="Som Master" />
        </div>
        <div className="dock-meter-box">
          <div className="dock-meter-labels">
            <span>Mixagem</span>
            <span className="tabular" id="dock-lufs">{s.liveMeter.momentaryLufs?.toFixed(1)??'-∞'} LUFS</span>
          </div>
          <div className="dock-vu-stack" aria-hidden="true">
            <div className="dock-vu-track"><div className="dock-vu-fill" id="dock-vu-l" style={peak(s.liveMeter.peakL)}></div></div>
            <div className="dock-vu-track"><div className="dock-vu-fill" id="dock-vu-r" style={peak(s.liveMeter.peakR)}></div></div>
          </div>
        </div>
      </div></footer></>:<article className="no-mix"><h2>{s.composing?'Compondo a paisagem sonora…':'Projeto sem mixagem'}</h2><p>{s.timelineCompositionError||s.project?.chat.at(-1)?.message}</p>
 {!s.composing&&<button className="glass-pill-btn" disabled={busy} onClick={()=>job(s.composeWithInternalEngine)}>Compor localmente</button>}{note}</article>}
 </div><dialog ref={layer} className="layer29" onClose={()=>setAdding(false)} onCancel={e=>{if(busy)e.preventDefault()}}><form onSubmit={e=>{
    e.preventDefault()
    const form=e.currentTarget, f=new FormData(form)
    if(!busy)void job(async()=>{
      await s.addRequestedLayer(String(f.get('name')),String(f.get('desc')))
      layer.current?.close()
      form.reset()
    },'Camada adicionada.')
 }}>
 <h2>Adicionar camada</h2>
 {adding&&<LayerIdeas busy={!!busy} add={item=>void job(async()=>{await s.addSuggestedLayer(item);layer.current?.close()},'Camada adicionada.')}/>}
 <strong>Ou descreva o som</strong>
 <label>Nome<input name="name" required maxLength={80} placeholder="Chuva forte"/></label>
 <label>Narrativa sonora<textarea required name="desc" rows={4} maxLength={1200} placeholder="Do início até 5 horas, mais fraca no meio e depois mais forte."/></label>
 <div className="ideas" aria-label="Ideias de evolução">
 {['Constante','Suavizar no meio','Crescer aos poucos'].map((label,index)=><button key={label} type="button" disabled={busy} onClick={e=>{
   const input=e.currentTarget.form!.elements.namedItem('desc') as HTMLTextAreaElement
   const phrase=['Do início ao fim, com intensidade constante.','Do início ao fim, mais fraca no meio e depois mais forte.','Começar mais fraca e depois aumentar gradualmente até o fim.'][index]
   input.setRangeText(phrase,input.selectionStart,input.selectionEnd,'select')
   input.focus()
 }}>{label}</button>)}
 </div>
 <small>Indique o intervalo e como o som muda. Sem horário, o som contínuo ocupa o projeto inteiro.</small>
 {note && <div role="alert">{note}</div>}
 <footer><button type="button" disabled={busy} onClick={()=>layer.current?.close()}>Cancelar</button><button className="blue" disabled={busy}>{busy?'Criando…':'Adicionar'}</button></footer></form></dialog></div>
}
import {Creative} from './Creative'
import {Toasts,toast,clearToastErrors} from './Toasts'
import {plural} from './text'
import {KeepManual} from './KeepManual'
import {cleanSound} from './components/ai-dock/dspPresets'
import {actionFor,type Action} from './shortcuts'
import {ShortcutsDialog} from './ShortcutsDialog'
import {setTools,useTools} from './components/timeline/tools'
import {nextMark} from './components/timeline/timeRange'
import {clipEnd} from './components/timeline/clipEdits'
