import {useMemo,useState,useEffect} from 'react'
type Row=Record<string,any>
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
