import {mountAtmosphere} from './directorAtmosphere.js'
import {mountProgress,mountHeader} from './directorProgress.js'
import {mountDrawer} from './directorDrawer.js'

export function mountDirector(frame){
  const doc=frame.contentDocument, win=frame.contentWindow
  const get=id=>doc.getElementById(id)
  const effects=mountAtmosphere(frame),progress=mountProgress(doc)
  const header=mountHeader(doc),drawer=mountDrawer(doc)
  const cancel=get('btn-cancel'),sheet=get('cancel-sheet')
  const keep=get('sheet-continue'),confirm=get('sheet-confirm-cancel')
  const main=doc.querySelector('main')
  const redo=get('act-redo'),preview=get('act-preview'),open=get('act-open')
  redo.onclick=()=>model.redo()
  preview.onclick=()=>model.toggle()
  open.onclick=()=>model.open()
  let model,raf=0,submitting=false
  sheet.inert=true
  function prompt(open){
    sheet.classList.toggle('open',open)
    sheet.inert=!open
    main.inert=open
    if(open)keep.focus()
    else if(!cancel.hidden)cancel.focus()
    else get('btn-toggle-drawer').focus()
  }
  cancel.onclick=()=>{
    if(model.error)model.back()
    else if(model.canCancel&&!submitting)prompt(true)
  }
  keep.onclick=()=>prompt(false)
  sheet.onclick=e=>{if(e.target===sheet)prompt(false)}
  confirm.onclick=()=>{
    if(!model.canCancel||submitting)return
    submitting=true
    prompt(false)
    cancel.disabled=true
    model.cancel()
  }
  function guard(event){
    const key=event.key
    if(key==='Escape'){
      event.preventDefault()
      if(!sheet.inert)prompt(false)
      else if(model?.done)model.open()
      else if(model?.error)model.back()
      else drawer.close()
    }else if(key==='Tab'&&!sheet.inert){
      event.preventDefault()
      if(doc.activeElement===keep)confirm.focus()
      else keep.focus()
    }else if(key==='F5'||event.ctrlKey&&['r','w','n','o'].includes(key.toLowerCase()))event.preventDefault()
  }
  function holdResult(){
    if(model?.done)model.hold()
  }
  doc.addEventListener('pointerdown',holdResult,true)
  doc.addEventListener('focusin',holdResult,true)
  doc.addEventListener('keydown',guard)
  function flush(){
    raf=0
    if(!model)return
    const running=!model.done&&!model.paused&&!model.error
    effects.run(running||model.done)
    for(const el of [redo,preview,open])el.hidden=!model.done
    redo.disabled=model.busy
    preview.classList.toggle('is-playing',model.playing)
    preview.setAttribute('aria-pressed',String(model.playing))
    preview.firstElementChild.textContent=model.playing?'Ⅱ':'▶'
    preview.lastElementChild.textContent=model.playing?'Pausar prévia':'Ouvir prévia'
    header.update(model,effects.motion)
    progress.update(model,effects.motion&&running)
    drawer.update(model,effects.motion&&running)
    get('notice').textContent=model.notice
    if(model.notice||model.error)submitting=false
    cancel.hidden=!model.canCancel&&!model.error&&!model.cancelling
    cancel.disabled=!!(submitting||model.cancelling)
    cancel.textContent=model.error?'Voltar e corrigir':model.cancelling?'Cancelando…':'Cancelar'
    if(!model.canCancel&&!sheet.inert)prompt(false)
  }
  function schedule(){
    if(!effects.motion||model?.done||model?.error){
      win.cancelAnimationFrame(raf)
      flush()
    }else if(!raf)raf=win.requestAnimationFrame(flush)
  }
  effects.onChange=schedule
  return {
    update(data){model=data;schedule()},
    dispose(){
      effects.onChange=null
      win.cancelAnimationFrame(raf)
      doc.removeEventListener('pointerdown',holdResult,true)
      doc.removeEventListener('focusin',holdResult,true)
      doc.removeEventListener('keydown',guard)
      redo.onclick=preview.onclick=open.onclick=null
      keep.onclick=cancel.onclick=confirm.onclick=sheet.onclick=null
      header.dispose();progress.dispose();effects.dispose();drawer.dispose()
    }
  }
}
