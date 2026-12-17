import {useState,useEffect,useRef} from 'react'
import {createPortal} from 'react-dom'
import {invoke} from '@tauri-apps/api/core'
import {open} from '@tauri-apps/plugin-dialog'
import {useStudio} from './stores/studioStore'
import './creative.css'
type Row=Record<string,any>
export const ci=(op:string,data:Row={}):Promise<any>=>invoke('creative_action',{op,data})
const tabs=['Canais','Originalidade','Memória','Calendário','IA local','Backup']
const modes=['Integrado','Local','Híbrido','Externo','Automático']
const fmt=(n:number)=>new Date(n*1000).toISOString().slice(11,19)
const field=(label:string,obj:Row,key:string,set:(x:Row)=>void,type='text')=><label>{label}<input type={type} value={obj[key]||''} onChange={e=>set({...obj,[key]:e.target.value})}/></label>
const choices=(values:string[],value:string,on:(s:string)=>void)=><select value={value} onChange={e=>on(e.target.value)}>{values.map(x=><option key={x}>{x}</option>)}</select>
const defaults={mode:'Integrado',model:'4B'}
const title=(a:Row,ch:string)=>a.channels?.find((x:Row)=>x.id===ch)?.name||'Meu canal'
export function personality(db:Row){
 const ch=db.channels.find((x:Row)=>x.id===db.selected)
 const recent=db.history.filter((r:Row)=>r.channel===ch?.id&&(!ch.reset||r.date>ch.reset)).slice(0,10)
 const counts:Record<string,number>={}
 for(const r of recent)for(const name of Object.keys(r.gains||{}))counts[name]=(counts[name]||0)+1
 const repeated=Object.keys(counts).filter(x=>counts[x]>=2).sort((a,b)=>counts[b]-counts[a]).slice(0,4)
 return [ch?.signature,ch?.avoid?'Evitar '+ch.avoid:'',ch?.learn&&repeated.length?'Variar as tomadas mais frequentes de '+repeated.join(', '):''].filter(Boolean).join('. ')
}
export async function localScene(db:Row,path:string,minutes:number,notes:string){
 const pref=db.prefs||defaults
 const model=pref.mode==='Automático'&&await invoke<string>('queue_summary').catch(()=>'')?'2B':pref.model
 const lang=db.channels.find((x:Row)=>x.id===db.selected)?.language||'Português'
 const v=await ci('vision',{path,minutes,notes:notes+' . Idioma do título: '+lang,model})
 const desc=(v.pistas.join(' ')+' '+v.narrativa).normalize('NFD').replace(/[\u0300-\u036f]/g,'').toLowerCase()
 const sounds:Record<string,[RegExp,string]>={B:[/arvor|folha|mata|florest/,'gotas nas folhas'],C:[/caban|casa|telhad|calha|beiral/,'gotas na calha'],D:[/asfalt|rua|estrada|calcada/,'água no asfalto'],E:[/lago|lagoa/,'chuva no lago'],F:[/riacho|rio\b|cachoeir|pedra/,'riacho entre pedras'],G:[/serra|montanha|vento|rajada/,'vento distante'],I:[/vidro|janela/,'chuva na janela']}
 const keep=[...new Set<string>(v.sons)].filter(k=>sounds[k]?.[0].test(desc)).map(k=>sounds[k][1])
 return {title:v.titulo.slice(0,100),text:[v.narrativa,keep.length?'Detalhes sugeridos para a cena — '+keep.join(' e ')+'.':''].join(' '),label:v.model+' · '+keep.length+' sugestões coerentes com o texto'}
}
export function Creative({compact=false,seek}:{compact?:boolean,seek?:(n:number)=>void}){
 const project=useStudio(s=>s.project),pid=seek?project?.info.project_id:undefined
 const [remove,confirmRemoval]=useState(false)
 const [db,D]=useState<Row>({}),[tab,T]=useState(-1),[draft,C]=useState<Row>({}),[prefs,P]=useState<Row>(defaults),[post,H]=useState<Row>({}),[report,R]=useState<Row>(),[proposal,A]=useState<Row>(),[projects,J]=useState<Row[]>([]),[pw,W]=useState(''),[pending,B]=useState(false),[msg,M]=useState(''),[all,G]=useState(false),[restore,U]=useState<Row>()
 const dialog=useRef<HTMLDialogElement>(null)
 const load=async()=>{const x=await ci('read',{project:pid});D(x);P({...defaults,...x.prefs});return x}
 const run=async(fn:()=>Promise<unknown>,done='')=>{B(true);M('');try{await fn();if(done)M(done)}catch(e){M(String(e))}finally{B(false)}}
 useEffect(()=>{const f=()=>{void load().catch(e=>M(String(e)))};f();window.addEventListener('ci-update',f);return()=>window.removeEventListener('ci-update',f)},[pid])
 useEffect(()=>{if(compact&&db.prefs?.warm&&['Local','Híbrido','Automático'].includes(prefs.mode))void ci('warm',{model:prefs.model}).catch(()=>{})},[compact,db.prefs?.warm,prefs.model,prefs.mode])
 const refresh=()=>window.dispatchEvent(new Event('ci-update'))
 const current=db.assigned||db.selected
 const channels:Row[]=db.channels||[]
 const history:Row[]=(db.history||[]).filter((x:Row)=>all||x.channel===current)
 const select=(value:string,on:(id:string)=>void)=><select style={{borderLeft:'4px solid '+(channels.find(x=>x.id===value)?.color||'#66d6cf')}} aria-label="Canal" disabled={pending} value={value||''} onChange={e=>on(e.target.value)}>{channels.map(x=><option value={x.id} key={x.id}>{x.name}</option>)}</select>
 const choose=(id:string)=>run(async()=>{await ci(pid?'bind':'select',pid?{project:pid,channel:id}:{id});refresh();C(channels.find(x=>x.id===id)||{});R(undefined);H({})})
 const audit=async()=>{A(undefined);const edl=useStudio.getState().project?.edl;if(edl&&pid)R(await ci('report',{edl}))}
 const show=(i:number,add=false)=>{T(i);M('');dialog.current?.showModal();void run(async()=>{const x=await load();if(i===0){C(add?{language:'Português',learn:true}:x.channels.find((c:Row)=>c.id===(x.assigned||x.selected)));J(await ci('projects'))}if(i===1){R(undefined);await audit()}})}
 const close=()=>{dialog.current?.close();W('');U(undefined);confirmRemoval(false);T(-1)}
 const folder=async(k:string)=>{const d=await open({directory:true});if(d)P({...prefs,[k]:d})}
 const save=async()=>{await ci('prefs',prefs);refresh()}
 const saveChannel=()=>run(async()=>{await ci('channel',draft);const x=await load();if(pid)await ci('bind',{project:pid,channel:x.selected});C(x.channels.find((z:Row)=>z.id===x.selected));J(await ci('projects'));refresh()},'Canal salvo.')
 const act=(op:string)=>run(async()=>{const out=await ci(op,{model:prefs.model});M(op==='models'?out.models.map((m:Row)=>m.name).join(' · ')||'Nenhum modelo baixado.':'Operação concluída.')})
 return <><div className="ci-trigger">{compact&&select(current,choose)}<button type="button" title="Creative Intelligence" onClick={()=>show(seek?1:0)}>{compact?'Canais':seek?'✦ Revisar':'✦ Inteligência'}</button>{compact&&<button type="button" title="Adicionar canal" onClick={()=>show(0,true)}>＋</button>}</div>
 {createPortal(<dialog className="ci-window" ref={dialog} onCancel={close} onKeyDown={e=>e.stopPropagation()} onClick={e=>e.stopPropagation()}>
 <div className="ci-bar"><strong>✦　Creative Intelligence</strong><button onClick={close} aria-label="Fechar inteligência">✕</button></div>
 <nav>{tabs.map((n,i)=><button key={i} className={tab===i?'ci-on':''} onClick={()=>show(i)} disabled={pending}>{n}</button>)}</nav>
 <div className="ci-body" key={tab}>
 <div className="ci-line"><small>{pid?'Canal deste projeto':'Canal de criação'}</small>{select(current,choose)}<span>{history.length} obras</span></div>
 {tab===0&&<><div className="ci-line"><h2>{draft.id?'Identidade do canal':'Novo canal'}</h2><button onClick={()=>C({language:'Português',learn:true})}>＋ Novo canal</button></div>
 <section className="ci-grid">{field('Nome',draft,'name',C)}{field('Grupo de canais',draft,'group',C)}{field('Idioma dos títulos',draft,'language',C)}{field('Cor de identificação',draft,'color',C,'color')}{field('Assinatura sonora',draft,'signature',C)}{field('Evitar na composição',draft,'avoid',C)}</section>
 <div className="ci-line"><label><input type="checkbox" checked={!!draft.learn} onChange={e=>C({...draft,learn:e.target.checked})}/> Aprender com as exportações</label><button onClick={()=>C({...draft,reset:new Date().toISOString()})}>Reiniciar preferências</button><button className="ci-on" disabled={pending||!draft.name?.trim()} onClick={saveChannel}>Salvar e usar</button></div>
 <p>Os grupos influenciam a escolha das gravações. Reiniciar preferências preserva as obras e as comparações de originalidade.</p>
 <h3>Projetos existentes</h3>{projects.map(x=><div key={x.id} className="ci-line"><span>{x.title}</span>{select(x.channel,id=>run(async()=>{await ci('bind',{project:x.id,channel:id});J(await ci('projects'));refresh()}))}</div>)}</>}
 {tab===1&&(!pid?<p>Abra uma sessão e clique em ✦ Revisar na timeline.</p>:report&&<>
 <div className="ci-grid">{['same','other'].map(k=>{const a=report[k];return <section key={k}><small>{k==='same'?'Neste canal':'Nos outros canais'}</small><h2>{a?Math.round(a.score)+'%':'Sem referência'}</h2>{a&&<><p>Mais próxima · {a.title} · {title(db,a.channel)}</p>{Object.entries({file:'Arquivo',overlap:'Trecho',order:'Posição',text:'Narrativa',sound:'Acústica semelhante'}).map(([id,label])=><div key={id} className="ci-line"><span>{label}</span><meter value={a[id]} max="1"/>{Math.round(a[id]*100)}%</div>)}</>}</section>})}</div>
 <p>Índice interno de diversidade. Abaixo dele, barras de semelhança. Cobertura acústica de {report.analyzed} em {report.count} trechos. A semelhança acústica é aproximada.</p>
 <div className="ci-line"><h3>{report.flags.length} alertas de reuso</h3><button disabled={pending} onClick={()=>run(audit)}>Recalcular</button></div>
 <div className="ci-map">{report.flags.map((f:Row)=><button key={f.seg} title={fmt(f.at)} style={{left:Math.min(99,100*f.at/(project?.info.duration_sec||1))+'%'}} onClick={()=>{seek?.(f.at);close()}}/>)}</div>
 {report.flags.map((f:Row)=>{const ids:string[]=report.protected||[],locked=ids.includes(f.seg);return <section key={f.seg}><b>{fmt(f.at)} · {f.name} · {f.pct}%</b><p>{f.title} · origem {fmt(f.a)} – {fmt(f.b)}</p><div className="ci-line"><button onClick={()=>{seek?.(f.at);close()}}>Ver na timeline</button><button disabled={pending} onClick={()=>run(async()=>{await ci('protect',{project:pid,ids:locked?ids.filter(x=>x!==f.seg):[...ids,f.seg]});await audit()})}>{locked?'Desproteger':'Proteger'}</button>
 <button disabled={pending||locked} onClick={()=>run(async()=>A({...await ci('propose',{seg:f.seg,edl:project?.edl}),seg:f.seg}))}>Sugerir troca</button></div>
 {proposal?.seg===f.seg&&proposal&&<div className="ci-line"><span>{proposal.name}</span><button className="ci-on" onClick={()=>run(async()=>{const st=useStudio.getState(),edl=structuredClone(st.project?.edl);const x=edl?.tracks.flatMap(t=>t.segments).find(y=>y.segment_id===f.seg);if(!edl||!x||x.source_clip_id!==proposal.old||st.project?.info.project_id!==pid||locked)throw Error('A sessão mudou. Recalcule o relatório.');x.source_clip_id=proposal.src;if(proposal.start!=null){x.source_start_sec=proposal.start;x.source_end_sec=proposal.end}delete edl.cached_calibration_gain;await st.saveEdl(edl);await audit()},'Troca salva. Use Desfazer na timeline para reverter.')}>Aplicar troca</button></div>}</section>})}</>)}


 {tab===2&&<><div className="ci-line"><h2>Exportações confirmadas</h2><label><input type="checkbox" checked={all} onChange={e=>G(e.target.checked)}/> Todos os canais</label></div>
 <p>{personality({...db,selected:current})||'As preferências serão calculadas com as próximas exportações.'}</p>
 {!history.length&&<section>Uma obra aparece aqui quando o Encoder conclui o trabalho. Testes e rascunhos ficam fora da contagem.</section>}
 {history.map(x=><section key={x.id}><small>{title(db,x.channel)} · {new Date(x.date).toLocaleString('pt-BR')}</small><h3>{x.title}</h3><p>{x.text}</p><p>{Object.entries(x.gains||{}).map(([k,v])=>k+' '+Number(v).toFixed(1)+' dB').join(' · ')}</p><button onClick={()=>{H({title:x.title,mix:x.id,channel:x.channel});T(3)}}>Planejar publicação</button></section>)}</>}
 {tab===3&&<><h2>Calendário editorial</h2><p>Registro manual de publicações. Nenhuma postagem automática no YouTube.</p>
 <section className="ci-grid">{field('Título',post,'title',H)}{field('Data',post,'date',H,'date')}{field('URL do vídeo',post,'url',H)}{field('Visualizações',post,'views',H,'number')}{field('Miniatura · caminho ou URL',post,'thumb',H)}{choices(['Planejado','Agendado','Publicado'],post.status||'Planejado',status=>H({...post,status}))}</section>
 <div className="ci-line"><button onClick={()=>H({})}>Limpar</button><button disabled={pending||!post.date||!post.title?.trim()} className="ci-on" onClick={()=>run(async()=>{await ci('post',{status:'Planejado',...post,channel:post.channel||current});H({});refresh()},'Registro salvo.')}>Salvar publicação</button></div>
 {(db.posts||[]).filter((x:Row)=>x.channel===current).sort((a:Row,b:Row)=>a.date.localeCompare(b.date)).map((x:Row)=><div key={x.id} className="ci-line"><b>{x.date}</b><span>{x.title} · {x.status}</span><button onClick={()=>H(x)}>Editar</button></div>)}</>}
 {tab===4&&<><h2>Direção e imagem</h2>
 <section className="ci-grid"><label>Modo{choices(modes,prefs.mode,mode=>P({...prefs,mode}))}</label><label>Qwen3-VL Instruct{choices(['4B','2B'],prefs.model,model=>{confirmRemoval(false);P({...prefs,model})})}</label></section>
 <p>Integrado preserva os provedores da v2. Local usa Ollama e o motor interno. Automático prefere o 2B durante uma exportação. Híbrido combina visão local e a direção dos Ajustes. Externo usa os provedores configurados nos Ajustes. Assistentes MCP podem exigir uma etapa manual.</p>
 <p>Nos modos Híbrido e Externo, o provedor escolhido pode receber a cena, a narrativa e dados do acervo. Verifique suas configurações antes de usar.</p>
 <label><input type="checkbox" checked={!!prefs.warm} onChange={e=>P({...prefs,warm:e.target.checked})}/> Preparar o modelo ao abrir Novo projeto</label>
 <div className="ci-line"><button className="ci-on" disabled={pending} onClick={()=>run(save,'Modo salvo.')}>Salvar modo</button><button onClick={()=>{close();useStudio.getState().setSettingsOpen(true)}}>Ajustes dos provedores</button></div>
 <h3>Ollama local</h3><p>Use o serviço na porta 11434 ou o pacote local na porta 19473. O download opcional requer internet e cerca de {prefs.model==='4B'?'3,3':'1,9'} GB.</p>
 <div className="ci-line">{Object.entries({models:'Listar modelos',pull:'Baixar modelo',warm:'Preparar agora',unload:'Liberar memória'}).map(([op,label])=><button key={op} disabled={pending} onClick={()=>act(op)}>{label}</button>)}</div></>}
 {tab===4&&<details><summary>Remover modelo do Ollama</summary><p>A remoção afeta os demais programas que usam o mesmo Ollama. O modelo poderá ser baixado novamente.</p><label><input type="checkbox" checked={remove} onChange={e=>confirmRemoval(e.target.checked)}/> Confirmo a remoção de Qwen3-VL {prefs.model} Instruct</label><button disabled={!remove||pending} onClick={()=>run(async()=>{await ci('remove_model',{model:prefs.model,confirm:'qwen3-vl:'+prefs.model.toLowerCase()+'-instruct'});confirmRemoval(false)},'Modelo removido.')}>Remover do disco</button></details>}
 {tab===5&&<><h2>Proteção da memória</h2><p>{db.path}</p>
 <p>A cópia inclui canais, histórico, assinaturas e calendário. Guarde projetos, gravações e configurações separadamente. O Drive sincroniza sua pasta fora do Bruma.</p>
 {['folder','drive'].map(k=><div key={k} className="ci-line"><button onClick={()=>void folder(k)}>{k==='drive'?'Pasta do Drive':'Pasta local'}</button><span>{prefs[k]||'Não configurada'}</span>{prefs[k]&&<button onClick={()=>P({...prefs,[k]:''})}>Desvincular</button>}</div>)}
 <label>Senha de recuperação<input type="password" autoComplete="new-password" value={pw} placeholder="Mínimo de 10 caracteres" onChange={e=>{W(e.target.value);U(undefined)}}/></label>
 <label><input type="checkbox" checked={!!prefs.auto} onChange={e=>P({...prefs,auto:e.target.checked})}/> Guardar senha no cofre do Windows e copiar automaticamente após alterações</label>
 <p>Guarde a senha em outro local. Retenção de 14 dias, 8 semanas e 12 meses. Na restauração, os registros existentes têm preferência.</p>
 <div className="ci-line"><button className="ci-on" disabled={pending} onClick={()=>run(async()=>{await save();await ci('backup',{password:pw,remember:prefs.auto});W('');refresh()},'Cópia criptografada concluída.')}>Salvar e copiar</button><button disabled={pending} onClick={()=>run(save,'Ajustes salvos.')}>Salvar ajustes</button>
 <button disabled={pending||pw.length<10} onClick={()=>run(async()=>{const path=await open({filters:[{name:'Bruma',extensions:['brumamemory']}]});if(path)U({path,count:await ci('restore',{password:pw,path})})})}>Verificar backup</button></div>
 {restore&&<section>{restore.count} registros novos em {restore.path} <button disabled={pending} onClick={()=>run(async()=>{await ci('restore',{path:restore.path,password:pw,apply:true});U(undefined);W('');refresh()},'Restauração concluída.')}>Confirmar restauração</button></section>}
 {db.last&&<p>{new Date(db.last.when).toLocaleString('pt-BR')} · {db.last.error||db.last.files?.join(' · ')}</p>}</>}
 </div><footer role="status">{pending?'Processando…':msg||'Bruma Studio 3.0　·　Creative Memory'}</footer>
 </dialog>,document.body)}</>
}

export function useCreativeMode(){
 const [v,set]=useState<Row>(defaults)
 useEffect(()=>{let alive=true;const load=()=>{void ci('mode').then(a=>{if(alive)set({...defaults,...a})}).catch(()=>{})};load();window.addEventListener('ci-update',load);return()=>{alive=false;window.removeEventListener('ci-update',load)}},[])
 return {vision:['Local','Automático','Híbrido'].includes(v.mode),internal:['Local','Automático'].includes(v.mode),label:v.mode==='Automático'?'Qwen · automático':'Qwen3-VL '+v.model}
}
