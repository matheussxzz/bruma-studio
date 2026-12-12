import {memo,useLayoutEffect,useRef,useState,type ReactNode,type ComponentProps} from 'react'
import {createPortal} from 'react-dom'
import {paint} from './landscape'
import './primitives.css'

export const Atmosphere=memo(()=> <div className="atmosphere-layer" aria-hidden>{[1,2,3,4].map(i=><i key={i} className={'atm-blob b'+i}/>)}</div>)

export function useSheen(paused=false){
 const ref=useRef<HTMLDivElement>(null)
 useLayoutEffect(()=>{
  const el=ref.current!
  if(!el||paused)return
  let x=0,y=0,a=0,b=0,id=0,pending:PointerEvent|undefined
  const root=document.documentElement
  const frame=()=>{
   id=0
   if(root.matches('.still,.window-minimized')||el.closest('[inert]')||root.dataset.shine==='false')return
   if(pending){
    const r=el.getBoundingClientRect()
    a=pending.type==='pointerleave'?0:pending.clientX-r.left-r.width/2
    b=pending.type==='pointerleave'?0:pending.clientY-r.top-r.height/2
    pending=undefined
   }
   x+=(a-x)*.19;y+=(b-y)*.19
   el.style.setProperty('--mx',x+'px');el.style.setProperty('--my',y+'px')
   if(Math.max(Math.abs(a-x),Math.abs(b-y))>.1)id=requestAnimationFrame(frame)
  }
  function move(e:PointerEvent){
   if(root.matches('.still,.window-minimized')||root.dataset.shine==='false')return
   pending=e
   if(!id)id=requestAnimationFrame(frame)
  }
  el.addEventListener('pointermove',move);el.addEventListener('pointerleave',move)
  return()=>{cancelAnimationFrame(id);el.removeEventListener('pointermove',move);el.removeEventListener('pointerleave',move)}
 },[paused])
 return ref
}

export const Landscape=memo(function Landscape({paused=false}:{paused?:boolean}){
 const ref=useRef<HTMLCanvasElement>(null)
 useLayoutEffect(()=>{
  if(paused)return
  const c=ref.current!,cache=document.createElement('canvas')
  let id=0
  function draw(){
   const w=c.clientWidth,h=c.clientHeight
   if(document.documentElement.classList.contains("window-minimized")||!w||!h||c.closest("[inert]"))return
   const d=Math.min(2,devicePixelRatio)
   c.width=Math.round(w*d);c.height=Math.round(h*d)
   paint(cache,w,h)
   c.getContext('2d')!.drawImage(cache,0,0,c.width,c.height)
  }
  const ro=new ResizeObserver(()=>{if(c.width===Math.round(c.clientWidth*Math.min(2,devicePixelRatio))&&c.height===Math.round(c.clientHeight*Math.min(2,devicePixelRatio)))return;clearTimeout(id);id=window.setTimeout(draw,110)})
  function resume(){
   if(!document.documentElement.classList.contains('window-minimized'))draw()
  }
  document.addEventListener('bruma-window-visibility',resume)
  draw();ro.observe(c)
  const io=new IntersectionObserver(([entry])=>c.parentElement?.classList.toggle("sleep21",!entry.isIntersecting))
  io.observe(c)
  return()=>{document.removeEventListener('bruma-window-visibility',resume);io.disconnect();ro.disconnect();clearTimeout(id)}
 },[paused])
 return <div aria-hidden className="land2"><canvas ref={ref}/><i/><b/><em/></div>
})
export function Fold({label,children,onOpen}:{label:ReactNode;children:ReactNode;onOpen?:(v:boolean)=>void}){
 const [open,set]=useState(false)
 return <div className="fold2"><button type="button" aria-expanded={open} onClick={()=>{set(!open);onOpen?.(!open)}}>{label}<span>⌄</span></button><div inert={!open}><div>{children}</div></div></div>
}

export function Choice(props:ComponentProps<'select'>){
 const select=useRef<HTMLSelectElement>(null),button=useRef<HTMLButtonElement>(null),menu=useRef<HTMLDivElement>(null)
 const [at,set]=useState(-1),[label,text]=useState('')
 const opened=at>=0
 useLayoutEffect(()=>{text(select.current?.selectedOptions[0]?.text??'')})
 function close(){set(-1);button.current?.focus({preventScroll:true})}
 function choose(i:number){
  const s=select.current!
  if(!s.options[i]||s.options[i].disabled)return
  s.selectedIndex=i;s.dispatchEvent(new Event('change',{bubbles:true}));close()
 }
 useLayoutEffect(()=>{
  if(!opened)return
  const m=menu.current!,btn=button.current!
  function position(){
   const r=btn.getBoundingClientRect(),width=Math.min(innerWidth-24,Math.max(250,r.width))
   const pane=btn.closest('.option-col,.composer-body')?.getBoundingClientRect()
   if(pane&&(r.bottom<pane.top||r.top>pane.bottom)){set(-1);return}
   const up=innerHeight-r.bottom<Math.min(340,m.scrollHeight+16)&&r.top>innerHeight-r.bottom
   Object.assign(m.style,{width:width+'px',left:Math.max(12,Math.min(innerWidth-width-12,r.left))+'px',top:up?'auto':r.bottom+5+'px',bottom:up?innerHeight-r.top+5+'px':'auto',maxHeight:Math.min(340,(up?r.top:innerHeight-r.bottom)-16)+'px'})
  }
  function outside(e:Event){if(!m.contains(e.target as Node)&&!btn.contains(e.target as Node))set(-1)}
  position()
  window.addEventListener('resize',position);window.addEventListener('scroll',position,true);window.addEventListener('pointerdown',outside,true)
  return()=>{window.removeEventListener('resize',position);window.removeEventListener('scroll',position,true);window.removeEventListener('pointerdown',outside,true)}
 },[opened])
 useLayoutEffect(()=>{if(opened){
  const item=menu.current?.children[at] as HTMLElement
  item?.focus({preventScroll:true})
  item?.scrollIntoView({block:'nearest'})
 }},[at])
 const items=Array.from(select.current?.options??[])
 function keys(e:React.KeyboardEvent){
  if(e.key==='Tab'){if(opened)close();return}
  if(!['Escape','ArrowDown','ArrowUp','Enter',' '].includes(e.key))return
  if(e.key==='Escape'&&!opened)return
  e.stopPropagation();e.preventDefault()
  if(e.key==='Escape')close()
  else if(!opened)set(Math.max(0,select.current!.selectedIndex))
  else if(e.key==='Enter'||e.key===' ')choose(at)
  else for(let step=1;step<=items.length;step++){
   const next=(at+items.length+(e.key==='ArrowDown'?step:-step))%items.length
   if(!items[next].disabled){set(next);break}
  }
 }
 return <><select {...props} ref={select} hidden/><button type="button" ref={button} disabled={props.disabled} title={props.title||label} className="choice2" aria-haspopup="listbox" aria-expanded={opened} onKeyDown={keys} onClick={()=>set(opened?-1:Math.max(0,select.current!.selectedIndex))}><span>{label}</span>⌄</button>
 {opened&&createPortal(<div ref={menu} role="listbox" className="lg2 glass-modal menu2" onKeyDown={keys} onClick={e=>e.stopPropagation()}>{items.map((o,i)=><button type="button" key={i} role="option" aria-selected={o.selected} aria-disabled={o.disabled} onClick={()=>choose(i)}>{o.text}</button>)}</div>,document.body)}</>
}
