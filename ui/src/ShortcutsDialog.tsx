import {useEffect,useState} from 'react'
import {ACTIONS,comboOf,customKeys,keysOf,remap,resetKeys,showKey,type Action} from './shortcuts'
import {setTools} from './components/timeline/tools'

const groups=[...new Set(Object.values(ACTIONS).map(a=>a[1]))]

/** Lista de todos os atalhos. Clique numa tecla e aperte a nova. */
export function ShortcutsDialog(){
 const [waiting,setWaiting]=useState<Action>(),[error,setError]=useState(''),[,redraw]=useState(0)
 useEffect(()=>{
  if(!waiting)return
  const press=(e:KeyboardEvent)=>{
   const combo=comboOf(e)
   if(!combo)return
   e.preventDefault();e.stopImmediatePropagation()
   setWaiting(undefined)
   if(combo==='Escape')return
   try{remap(waiting,combo);setError('')}catch(cause){setError((cause as Error).message)}
  }
  window.addEventListener('keydown',press,true)
  return()=>window.removeEventListener('keydown',press,true)
 },[waiting])
 return <dialog className="keys14" aria-label="Atalhos do editor" ref={d=>{if(d&&!d.open)d.showModal()}} onCancel={()=>setTools({help:false})} onClose={()=>setTools({help:false})}>
  <header><h2>Atalhos do editor</h2><button onClick={()=>{resetKeys();setError('');redraw(n=>n+1)}}>Voltar ao padrão</button><button className="blue" onClick={()=>setTools({help:false})}>Fechar</button></header>
  <p role={error?'alert':undefined}>{error||'Clique numa tecla e aperte a nova combinação. Esc cancela.'}</p>
  <div className="keys14-list">{groups.map(group=><section key={group}><h3>{group}</h3>{(Object.keys(ACTIONS) as Action[]).filter(id=>ACTIONS[id][1]===group).map(id=><div key={id}>
   <span>{ACTIONS[id][0]}</span>
   <button aria-pressed={waiting===id} aria-label={`Trocar a tecla de ${ACTIONS[id][0]}`} onClick={()=>setWaiting(id)}>{waiting===id?'Aperte a tecla…':keysOf(id).map(showKey).join('  ou  ')}</button>
   {customKeys()[id]&&<button title="Voltar esta ao padrão" aria-label={`Voltar ${ACTIONS[id][0]} ao padrão`} onClick={()=>{try{remap(id);setError('')}catch(cause){setError((cause as Error).message)}redraw(n=>n+1)}}>↺</button>}
  </div>)}</section>)}</div>
 </dialog>
}
