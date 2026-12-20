import {useEffect,useRef,useState} from 'react'
import {invoke} from '@tauri-apps/api/core'
import {ci} from './Creative'
import {useStudio} from './stores/studioStore'

const names={claude:'Claude Code',codex:'Codex',gemini:'Gemini CLI',antigravity:'Antigravity',qwen:'Qwen local'}
type Provider=keyof typeof names
const ids=Object.keys(names) as Provider[]
const labels:Record<string,string>={
 session:'Sessão ativa',login:'Entre na sua conta',key:'Chave salva',needs_key:'Falta a chave de API',
 unknown:'Verificação inconclusiva',missing:'CLI não encontrada',offline:'Servidor parado',checking:'Verificando…',
 register:'Configurar ponte MCP',outdated:'Atualizar ponte MCP',registered:'Ponte MCP registrada',empty:'Sem modelos Qwen'
}
const action=(provider:Provider,action:string)=>invoke<string>('provider_action',{provider,action})
async function status(id:Provider){
 if(id!=='qwen')return action(id,'status')
 try{
  const tags=await ci('models')
  const versions=tags.models.filter((m:{name:string})=>m.name.startsWith('qwen3-vl:')).map((m:{name:string})=>m.name.split(':')[1].split('-')[0].toUpperCase())
  return versions.length?'Online · '+versions.join(' e '):'empty'
 }catch{return 'offline'}
}
export function ProviderConnections({navigate}:{navigate?:(page:string)=>void}){
 const [states,set]=useState<Partial<Record<Provider,string>>>({})
 const [note,message]=useState<Partial<Record<Provider,string>>>({})
 const [working,work]=useState<Partial<Record<Provider,boolean>>>({})
 const [stamp,stampAt]=useState('')
 const [checking,check]=useState(false)
 const revision=useRef(0)
 const settings=useStudio(s=>s.settingsOpen)
 const update=(id:Provider,value:string)=>set(old=>({...old,[id]:value}))
 async function refresh(){
   const n=++revision.current
   check(true)
   void useStudio.getState().loadAiModels()
   await Promise.all(ids.map(async id=>{
     const value=await status(id).catch(()=> 'unknown')
     if(n===revision.current)update(id,value)
   }))
   if(n===revision.current){
     check(false)
     stampAt(new Date().toLocaleTimeString('pt-BR'))
   }
 }
 useEffect(()=>{
   if(!navigate&&settings)return
   void refresh()
   const onFocus=()=>{void refresh()}
   window.addEventListener('focus',onFocus)
   return ()=>{revision.current++;window.removeEventListener('focus',onFocus)}
 },[settings])
 async function run(id:Provider,op:string){
   if(op==='test'&&!confirm('Enviar apenas um pedido de confirmação a '+names[id]+'? O teste pode consumir sua cota. Nenhum projeto ou imagem será enviado.'))return
   if(op==='register'&&!confirm('Registrar o Bruma no Antigravity para acesso pelo chat via MCP?'))return
   const say=(value:string)=>message(old=>({...old,[id]:value}))
   work(old=>({...old,[id]:true}))
   say(op==='test'?'Aguardando resposta…':'')
   try{
     const result=await action(id,op)
     if(op==='login'){
       say('Conclua o login na janela oficial e volte ao Bruma.')
     }else if(op==='start'){
       say('Iniciando o Ollama…')
       for(let i=0;i<6;i++){
         await new Promise(resolve=>setTimeout(resolve,800))
         if(await status(id)!=='offline')break
       }
       say(await status(id)==='offline'?'O servidor não respondeu. Confira o Ollama.':'')
     }else if(op==='register'){
       say('Reinicie o Antigravity para carregar a ponte.')
       useStudio.setState({aiStatus:await invoke('get_ai_status')})
     }else say(result)
     await refresh()
   }catch(e){say(String(e))}
   finally{work(old=>({...old,[id]:false}))}
 }
 return <div className="provider-connections">
  <div className="connection-bar"><strong>Integrações de IA</strong>
   <small role="status">{checking?'Consultando provedores…':stamp&&'Verificado às '+stamp}</small>
   <button className="top-pill" type="button" disabled={checking} onClick={()=>{message({});void refresh()}}>Verificar novamente</button>
  </div>
  <div className="bruma-providers">{ids.map(id=>{
    const state=states[id]||'checking'
    const ready=['session','registered'].includes(state)||state.startsWith('Online')
    const btn=(title:string,op:string)=><button type="button" disabled={working[id]||checking} onClick={()=>void run(id,op)}>{title}</button>
    return <div key={id} data-provider={id} data-connected={ready}>
     <b>{names[id]}</b><span>{labels[state]||state}</span>
     {navigate&&state!=='checking'&&<>
      {state==='missing'?<small>Instale a CLI oficial e verifique novamente.</small>:<>
       {(id==='codex'||id==='claude')&&btn(state==='session'?'Refazer login':'Entrar','login')}
       {['codex','claude','gemini'].includes(id)&&state!=='needs_key'&&btn('Testar resposta','test')}
       {['codex','claude','gemini'].includes(id)&&<button type="button" onClick={()=>navigate('keys')}>{state==='key'?'Gerenciar chave':'Chave de API'}</button>}
       {id==='qwen'&&state==='offline'&&btn('Iniciar Qwen','start')}
       {id==='qwen'&&state==='empty'&&<small>Baixe em Inteligência → IA local.</small>}
       {id==='antigravity'&&btn(ready?'Registrar de novo':'Conectar MCP','register')}
      </>}
      {note[id]&&<small role="status">{note[id]}</small>}
     </>}
    </div>
  })}</div>
  {navigate&&<div className="model-note">Verificar consulta sessões e instalações. Testar resposta usa uma solicitação curta ao provedor. A chave salva tem prioridade sobre o login. Para o Antigravity, use o chat externo e importe a resposta.</div>}
 </div>
}
