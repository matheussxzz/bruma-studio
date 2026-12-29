import {useState} from 'react'
const KEY='bruma.variation.keep'
/** Ligado de fábrica: a variação leva os efeitos, as faixas e os nomes de atos que a pessoa fez. */
export const keepsManual=()=>localStorage.getItem(KEY)!=='0'
export function KeepManual({label='Manter meu trabalho manual'}:{label?:string}){
 const [on,set]=useState(keepsManual)
 return <label className="keep-manual" title="Leva para a variação seus efeitos, faixas criadas à mão e nomes de atos editados"><input type="checkbox" checked={on} onChange={e=>{localStorage.setItem(KEY,e.target.checked?'1':'0');set(e.target.checked)}}/>{label}</label>
}
