import './system.css'
const root=document.documentElement
const motion=matchMedia('(prefers-reduced-motion: reduce)')

export function optics(){
 const d=root.dataset
 d.sky=localStorage.getItem('sky18')||'0'
 d.atmosphere=['tahoe','nordic','cabin','graphite'][Number(d.sky)]
 root.style.setProperty('--frost18',(localStorage.getItem('blur18')||18)+'px')
 root.style.setProperty('--alpha18',String(Number(localStorage.getItem('alpha18')||85)/100))
 for(const key of ['opaque','motion','shine','rim','directorSystem','systemMotion'])d[key]=localStorage.getItem('bruma.appearance.'+key)??String(key!=='opaque'&&key!=='directorSystem'&&key!=='systemMotion')
 root.classList.toggle('reduced-transparency',d.opaque==='true')
 const calm=(d.systemMotion==='true'&&motion.matches)||d.motion==='false'
 // `calm` é a escolha da pessoa e vale no app todo; `still` também para o que se move com a janela escondida.
 root.classList.toggle('calm',calm)
 root.classList.toggle('still',calm||document.hidden)
}
document.addEventListener('visibilitychange',optics)
motion.addEventListener('change',optics)
optics()
