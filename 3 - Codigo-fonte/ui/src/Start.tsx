import {useListen,Ambient,Dock,Menu} from './liquid/Listen'
import {memo,useCallback} from 'react'
import {applyTheme} from './theme'
import {Atmosphere,Landscape,useSheen} from './liquid/Primitives'
import {listen} from '@tauri-apps/api/event'
import {EncoderButton} from "./Encoder"
import { useState,lazy,Suspense,useEffect } from 'react'
import { open } from '@tauri-apps/plugin-dialog'
import { useStudio } from './stores/studioStore'
import { Icon } from './components/apple/Icon'
import { FileMenu,fileNewEvent } from './components/home/FileMenu'
import { SENSATIONS } from './components/intake/sensations'
const Creator=lazy(()=>import('./Creator'))
import {version} from '../package.json'
import './bruma.css'
import './liquid/home.css'

import { api } from './ipc/api'
import { useRef } from 'react'
const Cover=memo(function Cover({path}:{path:string|null}){
 const ref=useRef<HTMLSpanElement>(null)
 const [url,set]=useState('')
 useEffect(()=>{
   if(!path || !ref.current)return
   let active=true
   const observer=new IntersectionObserver(([entry])=>{
     if(!entry.isIntersecting)return
     observer.disconnect()
     api.loadImagePreview(path).then(data=>{if(active)set(data)}).catch(()=>{})
   })
   observer.observe(ref.current)
   return ()=>{active=false;observer.disconnect()}
 },[path])
 return <span className="cover" ref={ref}>{url&&<img src={url} alt="" loading="lazy" decoding="async" onError={()=>set('')}/>}</span>
})
const ProjectTile=memo(function ProjectTile({p,busy,launch,hear,active}:{active:boolean;hear:ReturnType<typeof useListen>["start"];p:ReturnType<typeof useStudio.getState>['recentProjects'][number];busy:boolean;launch:(slug:string)=>void}){
 return <article className={"project-card"+(active?" is-playing":"")}><button className="open21" aria-label={"Abrir "+p.title} title={p.title} disabled={busy} onClick={()=>launch(p.slug)}/>
 <div className="project-thumb-wrap"><Cover path={p.image_path}/><button className="thumb-play-btn" disabled={busy} aria-label={active?"Pausar prévia":"Ouvir prévia"} onClick={()=>void hear(p)}>{active?'Ⅱ':'▶'}</button>
 <Menu label={'Opções de '+p.title} actions={[[active?'Pausar prévia':'Ouvir prévia',()=>void hear(p)],['Abrir no editor',()=>launch(p.slug)],['Copiar título',()=>void navigator.clipboard.writeText(p.title)]]}/></div><div className="project-meta"><div className="project-name">{p.title}</div><div className="project-sub">{Math.round(p.duration_sec/60)} min · {SENSATIONS.find(x=>x.id===p.sensation)?.label??'Paisagem sonora'}</div></div>
 </article>
})
export function Start(){
 const s=useStudio(), [tab,T]=useState(0),[query,Q]=useState(''),[err,E]=useState(''),[busy,B]=useState(false)
 const player=useListen(E)
 const [preset,show]=useState<string[]>()
 const [acoustic,progress]=useState<{done:number;total:number}>()
 useEffect(()=>{const off=listen<{done:number;total:number}>("acoustic-progress",e=>progress(e.payload)).catch(()=>null);return ()=>{void off.then(fn=>fn?.())}},[])
 const total=s.categories.reduce((a,b)=>a+b.count,0)
 const h=new Date().getHours()
 function create(){void player.stop().then(()=>show([]))}
 useEffect(()=>{const fn=()=>create();window.addEventListener(fileNewEvent,fn);return()=>window.removeEventListener(fileNewEvent,fn)},[])
 async function run(job:()=>Promise<unknown>){B(true);E('');try{await job()}catch(e){E(String(e))}finally{B(false)}}
 const launch=useCallback((slug:string)=>{void run(async()=>{await player.stop(false);await useStudio.getState().openProjectBySlug(slug)})},[player.stop])
 const scan=<button type="button" className="blue" disabled={s.scanning||busy} onClick={()=>run(s.refreshVault)}>{s.scanning?'Indexando '+s.scanProgress?.done+' / '+s.scanProgress?.total:total?'Atualizar acervo':'Indexar acervo'}</button>
 const error=err&&<p className="err21" role="alert">{err} <button onClick={()=>E("")}>×</button></p>
 const list=s.recentProjects.filter(p=>!tab||p.title.toLowerCase().includes(query.toLowerCase()))

 const [mini,toggle]=useState(false),[sort,order]=useState(false)
 const ref=useSheen(!!preset||tab!==0)
 function go(i:number){void player.stop();E('');Q('');T(i)}
 if(tab===1&&sort)list.sort((a,b)=>a.title.localeCompare(b.title,'pt-BR'))
 return <><div className={'home2 lg2'+(mini?' mini':'')} inert={!!preset} ref={ref}>
 <Atmosphere/><div className="viewport-shell" inert={player.loading&&!player.item?.ambient}><div className="app-window">
 <aside className="sidebar glass-chrome" aria-label="Navegação principal">
 <div className="sidebar-top-controls"><button className="icon-btn-sm" title="Alternar barra lateral" onClick={()=>toggle(!mini)}>☰</button></div>
 <div className="brand"><img width="38" src="/bruma.png" alt=""/><span className="brand-title">Bruma Studio</span></div>
 <nav className="nav-list"><div className="nav-indicator" style={{transform:'translateY('+tab*44+'px)'}}/>
 {(['drop','waves','folder','settings'] as const).map((icon,i)=>{
 const label=['Início','Projetos','Acervo','Ajustes'][i]
 return <button key={i} title={label} className={'nav-item '+(i===tab?'active':'')} aria-current={tab===i} onClick={()=>i===3?s.setSettingsOpen(true):go(i)}><span className="nav-item-left"><Icon name={icon} size={19}/><span>{label}</span></span>{i===1&&<span className="nav-count">{s.recentProjects.length}</span>}</button>})}</nav>
 <div className="sidebar-footer"><FileMenu/><small className="version-caption">Bruma Studio · v{version}</small></div></aside>
 <main className="main-area"><div className="main-scroll" key={tab}>
 <div className="homebar2"><h1 className="page-heading">{[ (h<6||h>=18?'Boa noite':h<12?'Bom dia':'Boa tarde')+', Matheus','Projetos','Acervo'][tab]}</h1>
 <div className="homebar2-right"><EncoderButton/>{tab===2?scan:tab===1?<button className="cta-primary cta-sm" onClick={create}>Novo projeto ＋</button>:<button className="top-pill glass-chrome" onClick={()=>go(2)}><Icon name="pulse"/>{s.scanning?'Indexando…':total?total+' gravações':'Configurar acervo'}</button>}
 <button className="top-circle glass-chrome" title="Alternar tema" onClick={()=>applyTheme(document.documentElement.dataset.mode==='dark'?'light':'dark')}>☼</button></div></div>
 {error}
 {tab===0?<><div className="hero-card"><Landscape paused={!!preset}/><Ambient player={player}/><div className="hero-scrim"/><div className="hero-content"><h2 className="hero-title">Crie uma<br/>paisagem sonora</h2><button className="cta-primary" onClick={create}>Novo projeto ＋</button></div><div className="hero-rim"/></div>
 <div className="section-head"><h2 className="section-title">Projetos recentes</h2><button className="link-subtle" onClick={()=>go(1)}>Ver todos</button></div></>:<div className="row"><input placeholder={tab===1?'Buscar projetos':'Buscar categorias'} value={query} onChange={e=>Q(e.target.value)}/>{tab===1&&<button onClick={()=>order(!sort)}>{sort?'A → Z':'Mais recentes'} ⌄</button>}</div>}
 {tab===2?<>{acoustic&&acoustic.done<acoustic.total&&<p role="status">Análise em segundo plano · {acoustic.done} de {acoustic.total}. Você já pode criar projetos.</p>}<p>{total} gravações · {s.categories.length} categorias</p>{s.settings?.vault_roots.map(r=><p key={r}>{r}</p>)}<div className="row"><button disabled={busy||s.scanning} onClick={()=>run(async()=>{const root=await open({directory:true,multiple:false,title:'Escolha uma pasta de gravações'});if(typeof root==='string')await s.setVaultRoots([...new Set([...(s.settings?.vault_roots??[]),root])])})}>＋ Adicionar pasta</button><button disabled={busy||s.scanning} onClick={()=>run(async()=>{const root=await open({directory:true,multiple:false,title:'Usar apenas esta pasta como acervo'});if(typeof root==='string'&&confirm('Substituir as pastas do catálogo por '+root+'? Os arquivos permanecerão no disco.'))await s.setVaultRoots([root])})}>Trocar acervo</button><button onClick={()=>s.setSettingsOpen(true,'library')}>Ajustes do acervo</button></div>
 {s.scanning&&<p>{s.scanProgress?.current}</p>}
 {s.categories.filter(c=>c.category.toLowerCase().includes(query.toLowerCase())).map(c=><div className="entry glass-surface" key={c.category}><Icon name="waves"/>{c.category}<small>{c.count} arquivos · {Math.round(c.total_duration_sec/60)} min</small></div>)}</>:<div className="projects-grid">{list.map(p=><ProjectTile key={p.project_id} p={p} busy={busy} launch={launch} hear={player.start} active={player.item?.id===p.project_id&&player.playing}/>)}{query&&!list.length?<p>Nenhum resultado.</p>:<button className="new-project-card" onClick={create}><span className="plus-medallion">＋</span>Novo projeto</button>}</div>}
 </div></main></div></div>
 <Dock player={player} cover={player.item?.ambient?<img src="/bruma.png" width="46" alt=""/>:<Cover path={player.item?.path??null}/>}/></div>{preset&&<Suspense fallback={<div className="modal-backdrop">Abrindo…</div>}><Creator preset={preset} close={()=>show(undefined)}/></Suspense>}</>
}
