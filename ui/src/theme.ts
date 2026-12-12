import './liquid/appearance'
const scheme=window.matchMedia('(prefers-color-scheme: light)')
export function applyTheme(value?:string){
 if(value)localStorage.setItem('audion-rain-theme',value)
 const saved=localStorage.getItem('audion-rain-theme')
 const mode=saved==='dark'||saved==='light'?saved:scheme.matches?'light':'dark'
 document.documentElement.dataset.mode=mode
 document.documentElement.dataset.theme=mode
 document.documentElement.style.colorScheme=mode
 window.dispatchEvent(new Event('resize'))
}
scheme.addEventListener('change',()=>applyTheme())
