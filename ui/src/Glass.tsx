import {useState,useEffect,useRef} from 'react'
import {invoke} from '@tauri-apps/api/core'
import {getCurrentWindow} from '@tauri-apps/api/window'
import {open} from '@tauri-apps/plugin-dialog'
import {useStudio} from './stores/studioStore'

import {api} from './ipc/api'
import {Icon} from './components/apple/Icon'

const skies=['Tahoe Chuva','Neblina Nórdica','Cabana à Noite','Estúdio Grafite']
import {optics} from './liquid/appearance'
export function Optics(){
 const [sky,set]=useState(document.documentElement.dataset.sky)
 return <section className="optics"><h3>Aparência</h3><div>{skies.map((name,i)=><button type="button" key={name} data-sky={i} aria-pressed={sky===String(i)} onClick={()=>{localStorage.setItem('sky18',String(i));set(String(i));optics()}}><i/>{name}</button>)}</div>
 {[['Desfoque','blur18',0,22,18,'px'],['Opacidade','alpha18',40,130,85,'%']].map(([name,key,min,max,val,unit])=><label key={key}>{name}<input type="range" min={min} max={max} defaultValue={localStorage.getItem(String(key))||val} onInput={e=>{localStorage.setItem(String(key),e.currentTarget.value);optics();e.currentTarget.nextElementSibling!.textContent=e.currentTarget.value+String(unit)}}/><output>{localStorage.getItem(String(key))||val}{unit}</output></label>)}
 {Object.entries({opaque:'Transparência reduzida',motion:'Animações, chuva e névoa',systemMotion:'Seguir movimento reduzido do Windows',shine:'Reflexo especular no cursor',rim:'Borda iridescente do Diretor',directorSystem:'Diretor · seguir transparência reduzida do Windows'}).map(([key,label])=><label key={key}>{label}<input type="checkbox" role="switch" defaultChecked={document.documentElement.dataset[key]==='true'} onChange={e=>{localStorage.setItem('bruma.appearance.'+key,String(e.target.checked));optics()}}/></label>)}</section>
}
const clock=(t:number)=>new Date(t*1000).toISOString().slice(11,19)
export function Capsule({message}:{message:(m:string)=>void}){
 const {project,playheadSec:t,refreshProject}=useStudio(),[editing,set]=useState(false)
 const edl=project?.edl
 if(!project)return null
 const marker=edl?.chapter_markers.filter(m=>m.time_sec<=t).at(-1)
 async function change(value:string){
   set(false)
   if(!value.trim()||value.trim()===project?.info.title)return
   try{await invoke('label_session',{projectId:project?.info.project_id,title:value});await refreshProject()}catch(e){message(String(e))}
 }
 return <div className="lcd-capsule"><canvas id="lcd-art" width={60} height={60}/><div className="lcd-text">
 {editing?<input className="lcd-title-input" maxLength={150} aria-label="Título da sessão" defaultValue={project.info.title} autoFocus onFocus={e=>e.target.select()} onBlur={e=>void change(e.target.value)} onKeyDown={e=>{e.stopPropagation();if(e.key==='Enter')e.currentTarget.blur();if(e.key==='Escape'){e.currentTarget.value=project.info.title;e.currentTarget.blur()}}}/>:<div className="lcd-title" title={project.info.title} role="button" tabIndex={0} onKeyDown={e=>{if(e.key==='Enter')set(true)}} onClick={()=>set(true)}>{project.info.title}</div>}
 {edl&&<div className="lcd-subtitle">{marker?.label||'Sessão'} · {clock(edl.total_duration_sec)} · {edl.tracks.length} {edl.tracks.length===1?'faixa':'faixas'} · {edl.sample_rate/1000} kHz · {edl.target_lufs} LUFS</div>}</div>
 <div className="lcd-progress-track"><div className="lcd-progress-fill" style={{width:'100%',transformOrigin:'left',transform:'scaleX('+(edl?t/edl.total_duration_sec:0)+')'}}/></div></div>
}
export function WindowDots(){return <div className="traffic-lights"><button className="tl-dot tl-red" title="Fechar Bruma" onClick={()=>getCurrentWindow().close()}/><button className="tl-dot tl-yellow" title="Minimizar" onClick={()=>getCurrentWindow().minimize()}/><button className="tl-dot tl-green" title="Maximizar ou restaurar" onClick={()=>getCurrentWindow().toggleMaximize()}/></div>}
export function StartMenu({home,stop}:{home:()=>void;stop:()=>void}){
 const pop=useRef<HTMLDetailsElement>(null)
 const [items,list]=useState<Awaited<ReturnType<typeof api.listProjects>>>([])
 const openProject=useStudio(s=>s.openProjectBySlug)
 return <>
 <details className="home18" ref={pop} onToggle={e=>{if(e.currentTarget.open)void api.listProjects().then(list)}} onBlur={e=>{if(!e.currentTarget.contains(e.relatedTarget as Node))e.currentTarget.open=false}}><summary className="glass-pill-btn"><Icon name="back"/>Início</summary><div><button onClick={home}>Página inicial</button><small>Projetos recentes</small>{items.slice(0,10).map(i=><button key={i.project_id} onClick={()=>{pop.current!.open=false;stop();void openProject(i.slug)}}>{i.title}</button>)}</div></details></>
}
export async function importSound(){
 const path=await open({multiple:false,filters:[{name:'Áudio',extensions:['wav','flac','mp3','aac','m4a','ogg','aif','aiff']}]})
 if(path){const s=useStudio.getState();await invoke('import_recording',{path,at:s.playheadSec});await s.refreshProject()}
}

// Optional audition bus. Native transport and export always read the project recordings.
export function Synth({stop}:{stop:()=>void}){
 const bus=useRef<AudioContext|null>(null)
 const [running,run]=useState(false)
 const playing=useStudio(s=>s.isPlaying)
 const session=useStudio(s=>s.project?.info.project_id)
 const timer=useRef(0)
 function silence(){
   clearInterval(timer.current)
   void bus.current?.close()
   bus.current=null
   run(false)
 }
 useEffect(()=>{if(playing)silence()},[playing])
 useEffect(()=>()=>{clearInterval(timer.current);void bus.current?.close();bus.current=null},[session])
 async function start(){
   if(bus.current){silence();return}
   stop()
   const ctx=bus.current=new AudioContext({latencyHint:'interactive'})
   await ctx.resume()
   if(bus.current!==ctx)return
   const state=useStudio.getState(), edl=state.project?.edl
   if(!edl){silence();return}
   const buffer=ctx.createBuffer(2,ctx.sampleRate*7,ctx.sampleRate)
   for(let c=0;c<2;c++){const a=buffer.getChannelData(c);for(let n=0;n<a.length;n++)a[n]=Math.random()*2-1}
   const guard=ctx.createDynamicsCompressor()
   guard.connect(ctx.destination)
   const channels=edl.tracks.map((track,i)=>{
     const name=track.name.toLowerCase()
     const thunder=track.role==='event_drama'||/trov/.test(name)
     const wind=/vento|wind/.test(name)
     const filter=ctx.createBiquadFilter()
     filter.type=thunder||wind?'lowpass':'bandpass'
     filter.frequency.value=thunder?95:wind?350:/zinco|metal/.test(name)?3900:/vidro/.test(name)?850:/folha/.test(name)?2900:/mata|floresta/.test(name)?1600:1150
     filter.Q.value=/zinco/.test(name)?2.4:0.45
     const noise=ctx.createBufferSource();noise.buffer=buffer;noise.loop=true
     noise.playbackRate.value=0.94+(i%9)*0.015
     noise.connect(filter);noise.start(0,i*1.31%7)
     const gate=ctx.createGain();gate.gain.value=0
     const pan=ctx.createStereoPanner()
     filter.connect(gate).connect(pan).connect(guard)
     if(wind){const lfo=ctx.createOscillator(),amount=ctx.createGain();lfo.frequency.value=.085;amount.gain.value=120;lfo.connect(amount).connect(filter.frequency);lfo.start()}
     return {gate,pan,thunder,id:track.id}
   })
   let prev=state.playheadSec,at=ctx.currentTime
   run(true)
   timer.current=window.setInterval(()=>{
      const live=useStudio.getState(),tracks=live.project?.edl?.tracks??[]
      if(live.isPlaying||bus.current!==ctx){silence();return}
      const now=ctx.currentTime
      const t=live.playheadSec===prev?prev+now-at:live.playheadSec
      if(t>=edl.total_duration_sec){silence();return}
      prev=t;at=now;live.setPlayhead(t)
      const solo=tracks.some(tr=>tr.solo)
      for(const {gate,pan,thunder,id} of channels){
        const tr=tracks.find(x=>x.id===id)
        const clip=tr?.segments.find(c=>c.timeline_start_sec<=t&&t<c.timeline_end_sec)
        const amp=tr&&clip&&!tr.mute&&(!solo||tr.solo)?Math.pow(10,tr.gain_db/20)*(thunder?0.48*Math.exp(-(t-clip.timeline_start_sec)/3):.095):0
        gate.gain.setTargetAtTime(amp,now,.012)
        pan.pan.setTargetAtTime(tr?.pan??0,now,.02)
      }
   },32)
 }
 return <button aria-pressed={running} title="Escuta sintetizada das camadas ativas. A exportação usa as gravações da sessão." onClick={()=>void start()}>{running?'Parar síntese':'Prévia sintética'}</button>
}
export function Meters({index}:{index?:number}){
 const m=useStudio(s=>s.liveMeter)
 const ref=useRef<HTMLDivElement>(null)
 useEffect(()=>{
  if(index===undefined)return
  function draw(e:Event){const pair=(e as CustomEvent<number[][]>).detail[index!]??[0,0]
   Array.from(ref.current?.children??[]).forEach((child,i)=>{(child as HTMLElement).style.transform='scaleY('+scale(pair[i])+')'})}
  window.addEventListener('levels18',draw);return()=>window.removeEventListener('levels18',draw)
 },[index])
 const scale=(v:number)=>Math.min(1,Math.max(0,1+Math.log10(Math.max(1e-4,v))/3))
 return <div className={index===undefined?'meter18 main18':'meter18'} ref={ref} title="Picos de saída L / R">{[m.peakL,m.peakR].map((x,i)=><i key={i} style={index===undefined?{transform:'scaleX('+scale(x)+')'}:undefined}/>)}</div>
}
export function useLevels(){
 const play=useStudio(s=>s.isPlaying)
 useEffect(()=>{
 let alive=true,reading=false
 const poll=async()=>{if(reading)return;reading=true
 try{const data=await invoke<number[][]>('channel_peaks')
 if(alive)window.dispatchEvent(new CustomEvent('levels18',{detail:play?data:[]}))}finally{reading=false}}
 void poll()
 const id=play?window.setInterval(poll,55):0
 return()=>{alive=false;clearInterval(id)}
 },[play])
}

