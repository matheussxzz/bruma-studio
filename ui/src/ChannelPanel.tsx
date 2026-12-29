import {useMemo,useState,useEffect} from 'react'
import {SENSATIONS} from './components/intake/sensations'
import {DSP_PRESETS} from './components/ai-dock/dspPresets'
type Row=Record<string,any>
const beds:[string,string][]=[['auto','Automática'],['off','Desligada'],['pink','Rosa'],['brown','Marrom'],['warm_sub','Grave quente']]
const palette=['#359bff','#28c9af','#ad84ff','#ffad50','#f76b94','#60c5f7']
export const emptyChannel=(n:number)=>({language:'Português',learn:true,color:palette[n%palette.length]})
const normalize=(s:string)=>s.trim().replace(/\s+/g,' ').toLocaleLowerCase('pt-BR')
const search=(s:string)=>normalize(s).normalize('NFD').replace(/[\u0300-\u036f]/g,'')
export function Badge({item}:{item:Row}){
 const color=/^#[0-9a-f]{6}$/i.test(item.color)?item.color:palette[0]
 return <i className="ch-badge" style={{background:'linear-gradient(145deg,'+color+',color-mix(in srgb,'+color+' 48%,#002151))'}}>{Array.from(String(item.name||'＋').trim())[0]?.toUpperCase()}</i>
}
type Props={channels:Row[],projects:Row[],history:Row[],draft:Row,set:(x:Row)=>void,current:string,pending:boolean,choose:(id:string)=>void,save:()=>void,bind:(project:string,id:string)=>void}
export function ChannelPanel({channels,projects,history,draft,set,current,pending,choose,save,bind}:Props){
 const [filter,F]=useState(''),[query,Q]=useState(''),[limit,L]=useState(20),[reset,Z]=useState(false)
 const stats=useMemo(()=>{
   const counts=new Map<string,number>()
   for(const v of history)counts.set(v.channel,(counts.get(v.channel)||0)+1)
   return counts
 },[history])
 const name=normalize(draft.name||'')
 const duplicate=!!name&&channels.some(c=>c.id!==draft.id&&normalize(c.name)===name)
 const visible=channels.filter(c=>search(c.name+' '+(c.group||'')).includes(search(filter)))
 const list=projects.filter(x=>search(x.title||'').includes(search(query)))
 useEffect(()=>Z(false),[draft.id])
 const model:Row=draft.template||{},template=(patch:Row)=>set({...draft,template:{...model,...patch}})
 const bed=model.bed===false?'off':model.bed?.kind??'auto',liked:string[]=model.sensations||[]
 const field=(label:string,k:string,placeholder:string)=><label>{label}<input name={'channel-'+k} value={draft[k]||''} placeholder={placeholder} onChange={e=>set({...draft,[k]:e.target.value})}/></label>
 return <div className="ch-layout">
 <aside><div className="ch-head"><h3>Canais · {channels.length}</h3><button type="button" title="Novo canal" aria-label="Novo canal" disabled={pending} onClick={()=>{set(emptyChannel(channels.length));F('');Z(false)}}>＋</button></div>
 <input type="search" placeholder="Buscar canal ou grupo" aria-label="Buscar canal ou grupo" value={filter} onChange={e=>F(e.target.value)}/>
 <div className="ch-list">{visible.map(c=><button key={c.id} disabled={pending} aria-pressed={c.id===current} onClick={()=>choose(c.id)}>
 <Badge item={c}/><span><b>{c.name}</b><small>{c.group?c.group+' · ':''}{stats.get(c.id)||0} {stats.get(c.id)===1?'obra':'obras'}</small></span>{c.id===current&&<em>✓</em>}</button>)}
 {!visible.length&&<p>Nenhum canal encontrado.</p>}</div>
 </aside>
 <div className="ch-editor">
 <div className="ch-head"><Badge item={draft}/><div><small>{draft.id?'Identidade sonora':'Criar identidade'}</small><h2>{draft.name?.trim()||'Novo canal'}</h2></div></div>
 <div className="ch-fields">{field('Nome do canal','name','Ex. Noites de chuva')}{field('Grupo de canais','group','Opcional')}
 {field('Idioma dos títulos','language','Português')}
 <div><small>Cor do canal</small><div className="ch-colors">{palette.map((color,i)=><button key={color} aria-label={['Azul','Verde','Violeta','Laranja','Rosa','Celeste'][i]} aria-pressed={(draft.color||palette[0])===color} style={{background:color}} onClick={()=>set({...draft,color})}/>)}<input aria-label="Cor personalizada" type="color" value={draft.color||palette[0]} onChange={e=>set({...draft,color:e.target.value})}/></div></div></div>
 {duplicate&&<p role="alert">Este nome já está em uso. Escolha outro ou abra o canal existente.</p>}
 {field('Assinatura sonora','signature','Ex. Chuva próxima na janela, com sons suaves ao fundo')}
 {field('Evitar na composição','avoid','Ex. Trovões, vozes e transições bruscas')}
 <details className="ch-links ch-model" open={!!draft.template}><summary>Modelo de som do canal</summary>
 <p>Vale para os próximos vídeos deste canal. Projetos prontos não mudam.</p>
 <div className="ch-fields"><label>EQ e reverb da chuva principal<select value={model.dsp?.id||''} onChange={e=>{const p=DSP_PRESETS.find(p=>p.id===e.target.value);template({dsp:p?{id:p.id,patch:p.patch}:null})}}><option value="">O motor escolhe</option>{DSP_PRESETS.map(p=><option key={p.id} value={p.id}>{p.label}</option>)}</select></label>
 <label>Cama de ruído<select value={bed} onChange={e=>{const v=e.target.value;template({bed:v==='auto'?null:v==='off'?false:{kind:v,level_db:model.bed?.level_db??-28}})}}>{beds.map(([id,label])=><option key={id} value={id}>{label}</option>)}</select></label>
 {model.bed&&<label>Volume da cama · {model.bed.level_db} dB<input type="range" min={-36} max={-16} step={1} value={model.bed.level_db} onChange={e=>template({bed:{...model.bed,level_db:+e.target.value}})}/></label>}</div>
 <label className="ch-learn"><input type="checkbox" checked={!!model.headphone} onChange={e=>template({headphone:e.target.checked})}/> Modo fone binaural</label>
 <div role="group" aria-label="Sensações preferidas"><small>Sensações preferidas · a primeira já vem marcada no novo projeto</small><div className="ch-moods">{SENSATIONS.map(m=>{const n=liked.indexOf(m.id);return <button key={m.id} aria-pressed={n>=0} onClick={()=>template({sensations:n>=0?liked.filter(x=>x!==m.id):[...liked,m.id]})}>{n>=0&&n+1+'. '}{m.label}</button>})}</div></div>
 {draft.template&&<button onClick={()=>{const {template:_,...rest}=draft;set(rest)}}>Tirar o modelo</button>}</details>
 <div className="ch-fields"><label>Mínimo de material diferente na chuva (vídeos de até 1 h), em %<input type="number" min={0} max={100} value={draft.base_min_pct??15} onChange={e=>set({...draft,base_min_pct:+e.target.value})}/></label>
 <label>Mínimo de gravações diferentes na chuva (vídeos longos)<input type="number" min={1} max={12} value={draft.base_min_recordings??3} onChange={e=>set({...draft,base_min_recordings:+e.target.value})}/></label></div>
 <label className="ch-learn"><input type="checkbox" checked={!!draft.learn} onChange={e=>set({...draft,learn:e.target.checked})}/> Aprender com as exportações</label>
 <div className="ch-actions">{draft.id?<button disabled={pending} onClick={()=>Z(!reset)}>Reiniciar aprendizado</button>:<button disabled={pending} onClick={()=>set(channels.find(c=>c.id===current)||{})}>Cancelar</button>}
 <button className="ci-on" disabled={pending||!name||duplicate} onClick={save}>{draft.id?'Salvar e usar':'Criar e usar'}</button></div>
 {reset&&<section>O histórico será preservado. Ao salvar, somente novas exportações orientarão as preferências. <button onClick={()=>{set({...draft,reset:new Date().toISOString()});Z(false)}}>Preparar reinício</button></section>}
 {draft.reset&&draft.reset!==channels.find(c=>c.id===draft.id)?.reset&&<p>Reinício pendente. Salve para aplicar. <button onClick={()=>set({...draft,reset:channels.find(c=>c.id===draft.id)?.reset})}>Desfazer</button></p>}
 <details className="ch-links"><summary>Projetos e vínculos · {projects.length}</summary>
 <p>Mudar o canal de um projeto mantém o histórico das exportações anteriores.</p>
 {!!projects.length&&<input type="search" aria-label="Buscar projeto" placeholder="Buscar projeto" value={query} onChange={e=>{Q(e.target.value);L(20)}}/>}
 {list.slice(0,limit).map(x=><div className="ci-line" key={x.id}><span>{x.title}</span><select aria-label={'Canal de '+x.title} disabled={pending} value={x.channel} onChange={e=>bind(x.id,e.target.value)}>{channels.map(c=><option key={c.id} value={c.id}>{c.name}</option>)}</select></div>)}
 {list.length>limit&&<button onClick={()=>L(limit+20)}>Ver mais projetos</button>}{!list.length&&<p>Nenhum projeto encontrado.</p>}</details>
 </div></div>
}
