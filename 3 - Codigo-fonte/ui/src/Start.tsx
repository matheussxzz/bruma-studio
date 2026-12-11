import { useState,lazy,Suspense,useEffect } from 'react'
import { open } from '@tauri-apps/plugin-dialog'
import { useStudio } from './stores/studioStore'
import { Icon } from './components/apple/Icon'
import { FileMenu,fileNewEvent } from './components/home/FileMenu'
import { SENSATIONS } from './components/intake/sensations'
const Creator=lazy(()=>import('./Creator'))
import {version} from '../package.json'
import './bruma.css'

const scenes=[
 ['Chuva na janela','dormir_profundo','Gotas no vidro, interior acolhedor, sem trovões.'],
 ['Chuva no lago','meditar','Água tranquila e chuva fraca ao ar livre.'],
 ['Chuva na floresta','relaxar','Chuva nas folhas com água corrente ao fundo.'],
 ['Temporal na serra','tempestade','Chuva forte com vento e trovões distantes.']
]
export function Start(){
 const s=useStudio(), [tab,T]=useState(0),[query,Q]=useState(''),[err,E]=useState(''),[busy,B]=useState(false)
 const [preset,show]=useState<string[]>()
 const total=s.categories.reduce((a,b)=>a+b.count,0)
 const h=new Date().getHours()
 function create(i=-1){
  show(scenes[i]??[])
 }
 useEffect(()=>{const fn=()=>create();window.addEventListener(fileNewEvent,fn);return()=>window.removeEventListener(fileNewEvent,fn)},[])
 async function run(job:()=>Promise<unknown>){B(true);E('');try{await job()}catch(e){E(String(e))}finally{B(false)}}
 const scan=<button type="button" className="blue" disabled={s.scanning||busy} onClick={()=>run(s.refreshVault)}>{s.scanning?'Indexando '+s.scanProgress?.done+' / '+s.scanProgress?.total:total?'Atualizar acervo':'Indexar acervo'}</button>
 const error=err&&<p role="alert">{err}</p>
 const list=s.recentProjects.filter(p=>!tab||p.title.toLowerCase().includes(query.toLowerCase()))
 return <><div className="start" inert={!!preset}>
 <aside inert={!!preset}><div className="brand"><img src="/bruma.png" alt="" width="44"/>Bruma Studio</div>
 {(['drop','waves','folder','settings'] as const).map((icon,i)=><button key={i} aria-current={tab===i} onClick={()=>{E('');if(i===3)s.setSettingsOpen(true);else T(i)}}><Icon name={icon} size={19}/>{['Início','Projetos','Acervo','Ajustes'][i]}</button>)}
 <div style={{flex:1}}/><FileMenu/><small>Bruma Studio · v{version}</small></aside>
 <main><div className="row"><h1>{[ (h<6||h>=18?'Boa noite':h<12?'Bom dia':'Boa tarde')+', Matheus','Projetos','Acervo'][tab]}</h1>
 {tab===2?scan:tab===1?<button className="blue" onClick={()=>create()}>Novo projeto ＋</button>:<button onClick={()=>T(2)}><Icon name="pulse"/>{s.scanning?'Indexando…':total?total+' gravações':'Configurar acervo'}</button>}</div>
 {error}
 {tab===0&&<><section className="vale"><div>Crie uma<br/>paisagem sonora</div><button className="blue" onClick={()=>create()}>Novo projeto ＋</button></section>
 <h2>Comece com uma cena</h2><div className="tiles">{scenes.map(([name,id],i)=><button key={name} onClick={()=>create(i)}><span style={{backgroundPosition:(i%2)*100+'% '+Math.floor(i/2)*100+'%'}}/><b>{name}</b><small>{SENSATIONS.find(x=>x.id===id)?.label}</small></button>)}</div></>}
 {tab===2?<><p>{total} gravações · {s.categories.length} categorias</p>{s.settings?.vault_roots.map(r=><p key={r}>{r}</p>)}<div className="row"><button disabled={busy||s.scanning} onClick={()=>run(async()=>{const root=await open({directory:true,multiple:false,title:'Escolha uma pasta de gravações'});if(typeof root==='string')await s.setVaultRoots([...new Set([...(s.settings?.vault_roots??[]),root])])})}>＋ Adicionar pasta</button><button disabled={busy||s.scanning} onClick={()=>run(async()=>{const root=await open({directory:true,multiple:false,title:'Usar apenas esta pasta como acervo'});if(typeof root==='string'&&confirm('Substituir as pastas do catálogo por '+root+'? Os arquivos permanecerão no disco.'))await s.setVaultRoots([root])})}>Trocar acervo</button><button onClick={()=>s.setSettingsOpen(true,'library')}>Ajustes do acervo</button></div>
 {s.scanning&&<p>{s.scanProgress?.current}</p>}
 {s.categories.map(c=><div className="entry" key={c.category}><Icon name="waves"/>{c.category}<small>{c.count} arquivos · {Math.round(c.total_duration_sec/60)} min</small></div>)}</>:<>
 {tab===1?<input placeholder="Buscar projetos" value={query} onChange={e=>Q(e.target.value)}/>:<h2>Projetos recentes</h2>}
 {!list.length&&<p>{query&&tab?'Nenhum resultado.':'Seus projetos aparecerão aqui.'}</p>}
 {list.slice(0,tab?undefined:5).map(p=><button className="entry" key={p.slug} disabled={busy} onClick={()=>run(()=>s.openProjectBySlug(p.slug))}><Icon name="waves"/>{p.title}<small>{Math.round(p.duration_sec/60)} min　 ›</small></button>)}</>}
 </main>
 </div>{preset&&<Suspense fallback={<div className="modal-backdrop">Abrindo…</div>}><Creator preset={preset} close={()=>show(undefined)}/></Suspense>}</>
}
