import {ci} from './Creative'
import {useStudio} from './stores/studioStore'

export async function chooseAi(role:string,value:string){
  const {aiModels:models,setAgentModel}=useStudio.getState()
  const image=role==='descritor_imagem'
      const prefs=await ci('mode')||{}
      const local=['Local','Automático'].includes(prefs.mode)
      const vision=local||prefs.mode==='Híbrido'
      const next={...prefs}
      if(image && value.startsWith('qwen-')){
        const model=value.slice(5)
        const internal=local||prefs.mode==='Direção local'||models?.roles.find(r=>r.role==='diretor')?.model==='studio-builtin'
        next.mode=model==='auto'?'Automático':internal?'Local':'Híbrido'
        if(model!=='auto')next.model=model
      }else{
        await setAgentModel(role,value)
        if(role==="diretor" && value==="studio-builtin" && !vision){next.mode="Direção local"}else if(image && vision){
          next.mode=local?'Direção local':'Integrado'
        }else if(role==="diretor" && prefs.mode==='Direção local'){
          next.mode='Integrado'
        }else if(role==="diretor" && vision){
          next.mode=value==='studio-builtin'?'Local':'Híbrido'
        }
      }
      if(next.mode!==prefs.mode||next.model!==prefs.model)await ci('prefs',next)
      window.dispatchEvent(new Event('ci-update'))
}
