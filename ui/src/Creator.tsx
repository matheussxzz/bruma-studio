import {useState,useMemo,useEffect,useRef} from 'react'
import {ci} from './Creative'
import {invoke} from './ipc/invoke'
import {useStudio} from './stores/studioStore'
import {NewProjectDialog} from './components/home/NewProjectDialog'
import {RainDirector} from './components/intake/RainDirector'
import {ProjectStateStore,useProjectState,sceneFromProject} from './components/intake/rainProjectState'
import {libraryScene,resizeScene} from './components/intake/rainScoreModel'
import {withSensation} from './components/intake/RainCreativeBrief'
import type {SensationId} from './ipc/types'
import type {LibraryFile} from './components/intake/rainAgentTools'
import './components/intake/rainStudio.css'
import './creator.css'
import './liquid/create.css'
export default function Creator({preset,close}:{preset:string[],close:()=>void}){
 useEffect(()=>{if(!useStudio.getState().timelineComposition)useStudio.setState({timelineCompositionError:null})},[])
 const [autoName,setAutoName]=useState('')
 const [name,N]=useState<string>(),[location,L]=useState(''),[exportDir,setExportDir]=useState(''),[files,F]=useState<LibraryFile[]>([])
 const scan=useStudio(s=>s.scanning)
 const [store]=useState(()=>{
 const id=(preset[1]||'dormir_profundo') as SensationId
 const sc=withSensation({...libraryScene,project_title:preset[0]||'',selected_assets:{}},id)
 const st=new ProjectStateStore(sc)
 st.editScene(sc,'user',{sensation:id,soundNarrative:preset[2]||''})
 return st})
 const [liked,setLiked]=useState<SensationId[]>([]),picked=useRef(!!preset[1])
 // O canal pode trocar com a janela aberta: a sensação preferida dele vale até a pessoa escolher outra.
 useEffect(()=>{let live=true
  const read=()=>void ci('read').then(db=>{
   const all:SensationId[]=db.channels?.find((c:{id:string})=>c.id===db.selected)?.template?.sensations??[]
   if(!live)return
   setLiked(all)
   if(all[0]&&!picked.current)store.editScene(withSensation(sceneFromProject(store.getSnapshot().project),all[0]),'user',{sensation:all[0]})
  }).catch(()=>{})
  read();window.addEventListener('channel-change',read)
  return()=>{live=false;window.removeEventListener('channel-change',read)}},[store])
 const {project,revision,canUndo}=useProjectState(store)
 const scene=useMemo(()=>sceneFromProject(project),[project])
 useEffect(()=>{let valid=true;if(!scan)void invoke<LibraryFile[]>('rain_library_files').then(v=>{if(valid)F(v)}).catch(()=>F([]));return()=>{valid=false}},[scan])
 return <NewProjectDialog mode="director" name={name??autoName} onName={N} durationSeconds={scene.duration_seconds}
 onDuration={v=>store.editScene(resizeScene(scene,Math.max(60,Math.min(39600,Math.round(v)))),'user')}
 location={location} onLocation={L} exportDir={exportDir} onExportDir={setExportDir} sensation={project.meta.sensation} notes={project.meta.extraNotes||''}
 preferred={liked} onSensation={id=>{picked.current=true;store.editScene(withSensation(scene,id,files.find(f=>/trovoadas/i.test(f.category))?.file),'user',{sensation:id})}}
 onNotes={extraNotes=>store.editScene(scene,'user',{extraNotes})}
 loopSeconds={project.meta.loopTailSeconds??0} onLoop={seconds=>store.dispatch([seconds?{op:'set',path:['meta','loopTailSeconds'],value:seconds}:{op:'remove',path:['meta','loopTailSeconds']}],'user')}
 onCancel={close} onCreate={()=>{}}>
 {(cancel,footer) => <RainDirector onVideoTitle={setAutoName} footer={footer} scene={scene} project={project} revision={revision} index={0} files={files} onChange={(next,extras)=>{
 const result=store.editScene(next,'ai',extras)
 const p=store.getSnapshot().project
 return {...result,project:p,scene:sceneFromProject(p)}
 }} onUndo={()=>store.undo()} canUndo={canUndo} onCompose={()=>{}} onBrief={()=>{}} onCancel={cancel} projectName={name?.trim()||undefined} location={location} exportDir={exportDir}/>}
 </NewProjectDialog>
}
