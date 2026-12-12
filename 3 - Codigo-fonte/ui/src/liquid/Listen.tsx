import {invoke} from '@tauri-apps/api/core'
import {useState,useRef,useEffect,useCallback,type ReactNode} from 'react'
import {createPortal} from 'react-dom'
import {api} from '../ipc/api'
import type {ProjectInfo} from '../ipc/types'
import {SENSATIONS} from '../components/intake/sensations'
import {optics} from './appearance'
import './listen.css'

const scenes=['Tahoe Chuva','Neblina Nórdica','Cabana à Noite','Estúdio Grafite']
const sounds=[/chuva|rain/i,/vento|wind|mata|forest/i,/fogo|fire|telhado|roof|janela/i,/vidro|glass|garoa|drizzle/i]
type Media={id:string;title:string;sub:string;path:string|null;ambient:boolean}
export function useListen(report:(s:string)=>void){
 const [item,set]=useState<Media>(),[playing,play]=useState(false),[loading,load]=useState(false)
 const [volume,volumeSet]=useState(.55)
 const audio=useRef<HTMLAudioElement|null>(null),seq=useRef(0),lock=useRef(false)
 const pending=useRef<Promise<boolean>|null>(null)
 const native=useRef(false),previous=useRef(''),timer=useRef(0)
 const stop=useCallback(async(restore=true)=>{
  if(lock.current)return
  clearInterval(timer.current)
  const wasNative=native.current,old=previous.current
  previous.current='';native.current=false
  seq.current++
  const a=audio.current
  if(a){a.onpause=a.onplaying=a.onerror=null;a.pause();a.removeAttribute('src');a.load()}
  audio.current=null;play(false);set(undefined);load(false)
  if(wasNative){
   lock.current=true;load(true)
   try{if(pending.current)await pending.current.catch(()=>false);await api.nativeStop();await api.nativeVolume(1);if(restore&&old)await api.openProject(old)}catch(e){report(String(e))}finally{lock.current=false;load(false)}
  }
 },[report])
 useEffect(()=>()=>{void stop(false)},[stop])
 useEffect(()=>{
  if(!playing||!native.current||loading)return
  let reading=false,live=true
  timer.current=window.setInterval(async()=>{
   if(reading)return
   reading=true
   try{
    const state=await api.nativePosition()
    if(live&&!lock.current&&!pending.current&&!state.is_playing){play(false)}
   }catch(e){if(live)report(String(e))}
   finally{reading=false}
  },500)
  return()=>{live=false;clearInterval(timer.current)}
 },[playing,report,loading])
 useEffect(()=>{
  if(!loading||item?.ambient)return
  function guard(e:KeyboardEvent){if(e.ctrlKey||e.metaKey){e.preventDefault();e.stopImmediatePropagation()}}
  window.addEventListener('keydown',guard,true)
  return()=>window.removeEventListener('keydown',guard,true)
 },[loading,item])
 const toggle=useCallback(async(button?:HTMLButtonElement)=>{
  const a=audio.current
  if(native.current){
   if(lock.current||pending.current)return
   const token=seq.current
   // Keep the warm path local to the button. No inert shell or loading render.
   const request=invoke<boolean>('native_preview_pause',{paused:playing})
   pending.current=request
   if(button){button.disabled=true;button.setAttribute('aria-busy','true')}
   try{
    const active=await request
    if(token!==seq.current)return
    if(!active&&!playing){
     lock.current=true;load(true)
     try{await api.nativePlay(0,localStorage.getItem('miniOutput24')??'')}
     finally{lock.current=false;load(false)}
    }
    play(!playing)
   }catch(e){if(token===seq.current)report(String(e))}
   finally{
    pending.current=null
    if(button&&token===seq.current){button.disabled=false;button.setAttribute('aria-busy','false')}
   }
   return
  }
  if(!a)return
  try{if(a.paused)await a.play();else a.pause()}catch(e){if(audio.current===a)report(String(e))}
 },[report,playing])
 const start=useCallback(async(p?:ProjectInfo,sky=Number(document.documentElement.dataset.sky),force=false)=>{
  if(lock.current)return
  const id=p?.project_id??'sky'+sky
  if(!force&&item?.id===id){await toggle();return}
  await stop();report('')
  const token=seq.current
  const desc:Media={id,title:p?.title??scenes[sky],sub:'Preparando prévia…',path:p?.image_path??null,ambient:!p}
  set(desc);load(true)
  try{
   let url:string
   if(p){
    lock.current=true
    const prev=await api.getProjectState()
    const changed=prev?.info.project_id!==id
    const state=changed?await api.openProject(p.slug):prev!
    native.current=true
    previous.current=changed&&prev?prev.info.slug:''
    if(!state.edl)throw Error('Este projeto ainda não tem uma mixagem. Abra o editor para conferir.')
    await api.nativeVolume(volume)
    await api.nativePlay(0,localStorage.getItem('miniOutput24')??'')
    desc.sub=Math.round(p.duration_sec/60)+' min · '+(SENSATIONS.find(x=>x.id===p.sensation)?.label??'Paisagem sonora')+' · '+state.edl.sample_rate/1000+' kHz'
    set({...desc});load(false);play(true)
    return
   }else{
    const files=await api.listLibrary()
    const matches=files.filter(f=>sounds[sky].test(f.category+' '+f.filename))
    const pool=matches.length?matches:files
    if(!pool.length)throw Error('Adicione gravações ao acervo para ouvir o ambiente.')
    const chosen=pool[sky%pool.length]
    const f=item?.ambient&&item.id!==id&&chosen.filename===item.sub
     ?pool.find(v=>v.filename!==item.sub)??files.find(v=>v.filename!==item.sub)??chosen:chosen
    desc.sub=f.filename
    url='data:audio/wav;base64,'+await api.libraryPreview(f.clip_id)
   }
   if(token!==seq.current)return
   const a=new Audio()
   audio.current=a;a.volume=volume;a.loop=!p
   a.onplaying=()=>play(true);a.onpause=()=>play(false)
   a.onerror=()=>{if(token===seq.current){stop();report('Não foi possível reproduzir o arquivo de prévia.')}}
   a.src=url
   set({...desc});load(false)
   await a.play()
  }catch(e){if(token===seq.current){lock.current=false;await stop();report(String(e))}}
  finally{if(p)lock.current=false}
 },[item,stop,report,toggle,volume])
 return {item,playing,loading,stop,toggle,start,volume,change:(v:number)=>{volumeSet(v);if(audio.current)audio.current.volume=v;if(native.current)void api.nativeVolume(v).catch(e=>report(String(e)))}}
}
type Player=ReturnType<typeof useListen>

export function Menu({label,actions}:{label:string;actions:[string,()=>void][]}){
 const [open,set]=useState(false)
 const button=useRef<HTMLButtonElement>(null),pop=useRef<HTMLDivElement>(null)
 useEffect(()=>{
  if(!open)return
  const el=pop.current!,anchor=button.current!
  function place(){
   const r=anchor.getBoundingClientRect()
   el.style.left=Math.max(8,Math.min(innerWidth-el.offsetWidth-8,r.right-el.offsetWidth))+'px'
   el.style.top=(r.bottom+el.offsetHeight+12>innerHeight?r.top-el.offsetHeight-6:r.bottom+6)+'px'
  }
  function outside(e:Event){if(!el.contains(e.target as Node)&&!anchor.contains(e.target as Node))set(false)}
  place();el.querySelector('button')?.focus({preventScroll:true})
  window.addEventListener('pointerdown',outside,true);window.addEventListener('scroll',place,true);window.addEventListener('resize',place)
  return()=>{window.removeEventListener('pointerdown',outside,true);window.removeEventListener('scroll',place,true);window.removeEventListener('resize',place)}
 },[open])
 return <><button ref={button} className="more21" aria-label={label} aria-haspopup="menu" aria-expanded={open} onClick={()=>set(!open)}>•••</button>
 {open&&createPortal(<div role="menu" ref={pop} className="lg2 glass-modal menu2 morepop21" onKeyDown={e=>{
 const all=Array.from(pop.current!.querySelectorAll('button'))
 if(['Escape','Tab'].includes(e.key)){set(false);button.current?.focus()}
 if(e.key==='ArrowUp'||e.key==='ArrowDown'){e.preventDefault();all[(all.indexOf(document.activeElement as HTMLButtonElement)+all.length+(e.key==='ArrowUp'?-1:1))%all.length].focus()}
 }}>{actions.map(([name,act])=><button key={name} role="menuitem" onClick={()=>{set(false);act()}}>{name}</button>)}</div>,document.body)}</>
}
export function Ambient({player}:{player:Player}){
 const active=player.item?.ambient&&player.playing
 return <div className="ambient21"><button className={'hero-ambient-btn'+(active?' playing':'')} aria-pressed={!!active} disabled={player.loading} onClick={()=>void player.start()}>{active?'Ⅱ':'▷'} Ambiente</button>
 <Menu label="Trocar ambiente" actions={scenes.map((s,i)=>[s,()=>{localStorage.setItem('sky18',String(i));optics();void player.start(undefined,i,true)}])}/></div>
}
export function Dock({player,cover}:{player:Player;cover:ReactNode}){
 const {item,playing,volume,loading}=player
 if(!item)return null
 return <div className="mini-player visible glass-chrome" role="region" aria-label="Prévia de áudio">
 <div className="mp-thumb">{cover}</div><div className="mp-info"><div className="mp-title" title={item.title}>{item.title}</div><div className="mp-sub" role="status">{item.sub}</div></div>
 <button disabled={loading} className="mp-play-btn" aria-busy={loading} title={loading?'Aguarde…':playing?'Pausar':'Reproduzir'} aria-label={playing?'Pausar':'Reproduzir'} onClick={e=>void player.toggle(e.currentTarget)}>
 <svg width="19" height="19" viewBox="0 0 24 24" fill="currentColor" aria-hidden="true">
 {playing!==loading?<><rect x="5" y="4" width="5" height="16" rx="1.4"/><rect x="14" y="4" width="5" height="16" rx="1.4"/></>:<path d="M6 4.4Q6 2.8 7.6 3.6L21 11.2Q22.3 12 21 12.8L7.6 20.4Q6 21.2 6 19.6Z"/>}
 </svg></button>
 <label className="mp-vol">♪<input aria-label="Volume da prévia" type="range" min={0} max={1} style={{'--level':volume*100+'%'} as React.CSSProperties} step={.01} disabled={loading} value={volume} onChange={e=>player.change(Number(e.target.value))}/></label>
 <button className="dismiss21" aria-label="Fechar prévia" disabled={loading&&!item.ambient} onClick={()=>void player.stop()}>×</button></div>
}
