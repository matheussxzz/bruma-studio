import {useEffect,useState} from 'react'
import {create} from 'zustand'

type Options={error?:boolean;sticky?:boolean;ms?:number;action?:{label:string;run:()=>void}}
type Item=Options&{id:number;text:string}
const useToasts=create<{items:Item[]}>(()=>({items:[]}))
let next=0
const drop=(id:number)=>useToasts.setState(s=>({items:s.items.filter(t=>t.id!==id)}))

/** Aviso no canto. Os de sucesso somem em 3 s; erro e `sticky` ficam até a pessoa fechar. */
export function toast(text:string,options:Options={}){
 const id=++next
 useToasts.setState(s=>({items:[...s.items.filter(t=>t.text!==text),{...options,id,text}].slice(-4)}))
}
export const clearToastErrors=()=>useToasts.setState(s=>s.items.some(t=>t.error)?{items:s.items.filter(t=>!t.error)}:s)

function Toast({item}:{item:Item}){
 const [leaving,leave]=useState(false)
 useEffect(()=>{
  if(item.error||item.sticky)return
  const timer=window.setTimeout(()=>leave(true),item.ms??3000)
  return()=>window.clearTimeout(timer)
 },[item])
 // Sai pelo relógio, não pelo fim da transição: com animações desligadas ela nunca termina.
 useEffect(()=>{
  if(!leaving)return
  const timer=window.setTimeout(()=>drop(item.id),180)
  return()=>window.clearTimeout(timer)
 },[leaving,item.id])
 return <div className={'toast'+(item.error?' is-error':'')+(leaving?' leaving':'')} role={item.error?'alert':'status'}>
  <span>{item.text}</span>
  {item.action&&<button className="toast-act" onClick={()=>{drop(item.id);item.action!.run()}}>{item.action.label}</button>}
  <button aria-label="Fechar aviso" onClick={()=>drop(item.id)}>×</button>
 </div>
}
export function Toasts(){
 const items=useToasts(s=>s.items)
 return <div className="toasts">{items.map(item=><Toast key={item.id} item={item}/>)}</div>
}
