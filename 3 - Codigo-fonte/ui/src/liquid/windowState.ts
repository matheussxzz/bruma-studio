import {isTauri} from '@tauri-apps/api/core'
import {getCurrentWindow} from '@tauri-apps/api/window'

// WebView2 may keep document.hidden false for an iconified Windows window.
export function observeWindow(){
 if(!isTauri())return
 const host=getCurrentWindow()
 const root=document.documentElement
 const off:Array<()=>void>=[]
 let closed=false,reading=false,again=false,timer=0
 async function sync(){
  if(closed)return
  if(reading){again=true;return}
  reading=true
  window.clearTimeout(timer)
  try{
   const minimized=await host.isMinimized()
   if(!closed&&root.classList.contains('window-minimized')!==minimized){
    root.classList.toggle('window-minimized',minimized)
    document.dispatchEvent(new Event('bruma-window-visibility'))
   }
  }catch(error){console.warn('Estado da janela indisponível',error)}
  finally{
   reading=false
   // Some taskbar transitions send no resize. Only poll while away.
   if(!closed&&(again||!document.hasFocus()||root.classList.contains('window-minimized'))){
    timer=window.setTimeout(sync,again?0:400)
   }
   again=false
  }
 }
 for(const listener of [host.onResized(sync),host.onFocusChanged(sync)]){
  void listener.then(remove=>{if(closed)remove();else off.push(remove)})
 }
 window.addEventListener('focus',sync)
 window.addEventListener('blur',sync)
 document.addEventListener('visibilitychange',sync)
 void sync()
 window.addEventListener('pagehide',()=>{
  closed=true
  window.clearTimeout(timer)
  off.forEach(remove=>remove())
  window.removeEventListener('focus',sync)
  window.removeEventListener('blur',sync)
  document.removeEventListener('visibilitychange',sync)
 },{once:true})
}
