import { useState } from 'react'
import { ci } from '../../Creative'
import { useStudio } from '../../stores/studioStore'
import './team.css'

export type Draft={titulo:string;titulos:string[];narrativa:string;model:string;starts:number[];names:string[];raw?:unknown}
export const initialTeam={enabled:false,preview:true,writer:'claude-sonnet-5-5',planner:'gpt-6.3-astra',response:''}
type Team=typeof initialTeam
export type Request={path:string;notes:string;previous:string;seconds:number;chosen?:string[]}
export function TeamPanel({team,update,locked,host,sheet,prompt,drafts,choose,active,title,error}:{
 team:Team;update:(t:Team)=>void;locked:boolean;host:string;/** A cena veio de um vídeo: o assistente recebe a grade de quadros. */sheet:boolean;prompt:()=>Promise<string>
 drafts:Draft[];choose:(value:string)=>void;active:boolean;title:string;error:(message:string)=>void
}){
 const models=useStudio(s=>s.aiModels?.models)??[]
 const [copied,mark]=useState(false)
 const patch=(p:Partial<Team>)=>update({...team,...p})
 const providers=(id:string)=>models.filter(m=>(m.provider===id||(id==='codex'&&m.provider==='claude'))&&m.vision)
 const modelSelect=(role:'writer'|'planner',label:string,id:string)=>{
   const list=providers(id)
   return <label>{label}<select disabled={locked} value={team[role]} onChange={e=>patch({[role]:e.target.value})}>
     {!list.some(m=>m.id===team[role])&&<option disabled value={team[role]}>Escolha o modelo</option>}
     {list.map(m=><option key={m.id} value={m.id}>{m.provider==='codex'?'Codex · ':''}{m.label}</option>)}
   </select></label>
 }
 return <section className="direction-team" aria-label="Direção Criativa Multi-IA">
   <div className="direction-head"><strong>Direção criativa</strong>
    <div>{[false,true].map((enabled,i)=><button key={i} type="button" aria-pressed={enabled===team.enabled} disabled={locked} onClick={()=>patch({enabled,response:''})}>{enabled?'Multi-IA':'Individual'}</button>)}</div>
   </div>
   {team.enabled&&<>
    <div className="direction-roles">{modelSelect('writer','Narrativa · Claude Code','claude')}{modelSelect('planner','Revisão e mapa','codex')}</div>
    <label className="direction-check"><input disabled={locked} type="checkbox" checked={team.preview} onChange={e=>patch({preview:e.target.checked})}/> Pré-análise local com Qwen 4B</label>
    <p>Ao analisar, o redator e o revisor recebem a imagem (ou os quadros do vídeo) e as propostas. O revisor também recebe os nomes do acervo elegível. A equipe substitui o descritor individual nesta análise.</p>
   </>}
   {(team.enabled||host)&&<details open={!!host&&!team.enabled}>
    <summary>{team.enabled?'Antigravity · contribuição opcional':host+' · importar análise'}</summary>
    <p>Copie o pedido e envie {sheet?"com a imagem aberta em Ver quadros":"com a mesma imagem"} no chat do assistente. Cole o JSON abaixo e clique em Analisar {sheet?"vídeo":"imagem"}.</p>
    <button type="button" disabled={locked} onClick={async()=>{try{await navigator.clipboard.writeText(await prompt());mark(true);setTimeout(()=>mark(false),2000)}catch(e){error(String(e))}}}>{copied?'Pedido copiado':'Copiar pedido'}</button>
    <textarea aria-label="Resposta externa" rows={3} placeholder="Cole o JSON da resposta" value={team.response} disabled={locked} onChange={e=>patch({response:e.target.value})}/>
   </details>}
   {drafts.length>0&&<details className="direction-results"><summary>Propostas e títulos · {drafts.length}</summary>
     {drafts.map((d,i)=><div key={i}><strong>{d.model}</strong>{d.titulos.map(t=><button type="button" key={t} disabled={locked} aria-pressed={title===t} onClick={()=>choose(t)}>{t}</button>)}<details><summary>Ler narrativa</summary><p>{d.narrativa}</p></details></div>)}
    </details>}
   {active&&<span role="status">Revise os títulos antes de gerar o áudio.</span>}
 </section>
}
export async function runDrafts(req:Request,team:Team,model:string,isLocal:boolean,
  current:()=>boolean,progress:(s:string)=>void,accept:(d:Draft)=>void){
 const refs:Draft[]=[]
 const run=async(id:string,label:string,local=false)=>{
   if(!current())throw Error('Análise interrompida')
   progress(label)
   const draft:Draft=await ci(local?'vision':'direction_draft',{...req,model:id,
    references:local?[]:refs.map(d=>({origem:d.model,proposta:d.raw})),
    response:id.startsWith('mcp-')?team.response.trim():undefined})
   if(!current())throw Error('Análise interrompida')
   refs.push(draft)
   accept(draft)
 }
 if(team.enabled){
   if(team.response.trim())await run('mcp-antigravity','Validando a proposta do Antigravity')
   if(team.preview)await run('4B','Qwen 4B · lendo a imagem',true)
   await run(team.writer,'Claude Code · escrevendo títulos e narrativa')
 }else{
   if(model.startsWith('mcp-')&&!team.response.trim())throw Error('Copie o pedido e importe a resposta do assistente antes de analisar.')
   await run(model,isLocal?'Qwen · lendo a imagem':'Preparando a narrativa',isLocal)
 }
 return refs
}
