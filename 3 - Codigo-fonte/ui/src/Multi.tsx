import {Meters,useLevels} from './Glass'
const P:Record<string,string[]> = {
  menu: ["M4 7h16", "M4 12h16", "M4 17h16"], zoom: ["M10 17a7 7 0 100-14 7 7 0 000 14z", "M20 20l-5-5", "M7 10h6", "M10 7v6"],
  move: ["M5 12h14", "M8 9l-3 3 3 3", "M16 9l3 3-3 3"], chev: ["M6 9l6 6 6-6"], arrow: ["M4 12h14", "M13 7l5 5-5 5"],
  "au-loop": ["M4 9h13l-3-3", "M20 15H7l3 3"], "au-fx": ["M5 19c4 0 3-14 7-14", "M8 11h6", "M14 14l5 5", "M19 14l-5 5"],
  "au-send": ["M4 12h10", "M11 8l4 4-4 4", "M18 5v14"], "au-eq": ["M5 20V10", "M12 20V4", "M19 20v-7", "M3 10h4", "M10 8h4", "M17 13h4"],
  "au-a": ["M5 5v14", "M5 12h14", "M15 8l4 4-4 4"], "au-b": ["M12 4v16", "M4 9l4 3-4 3", "M20 9l-4 3 4 3"],
  "au-snap": ["M7 4v7a5 5 0 0010 0V4", "M7 8h3", "M14 8h3"], "au-mark": ["M7 3h10v12l-5 5-5-5z"],
  "au-stop": ["M6 6h12v12H6z"], "au-play": ["M7 5l11 7-11 7z"], "au-pause": ["M8 5v14", "M16 5v14"], "au-start": ["M6 5v14", "M18 5l-9 7 9 7z"],
  "au-rew": ["M11 18l-7-6 7-6v12z", "M20 18l-7-6 7-6v12z"], "au-ff": ["M13 6l7 6-7 6V6z", "M4 6l7 6-7 6V6z"], "au-end": ["M18 5v14", "M6 5l9 7-9 7z"],
  "au-rec": ["M12 18a6 6 0 100-12 6 6 0 000 12z"], "au-loop2": ["M5 10V8h12l-3-3", "M19 14v2H7l3 3"], "au-skip": ["M4 12h3", "M17 12h3", "M8 8l4 4-4 4", "M16 8l-4 4 4 4"],
  "z-in": ["M10 17a7 7 0 100-14 7 7 0 000 14z", "M20 20l-5-5", "M7 10h6", "M10 7v6"], "z-out": ["M10 17a7 7 0 100-14 7 7 0 000 14z", "M20 20l-5-5", "M7 10h6"],
  "z-fit": ["M10 17a7 7 0 100-14 7 7 0 000 14z", "M20 20l-5-5", "M7 8v4h6V8"],
};

import {useStudio} from './stores/studioStore'
import {trackAccent} from './components/timeline/trackPalette'
export function SymbolIcon({name}:{name:string}){
 return <svg width="17" height="17" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.7" aria-hidden="true">{P[name].map((d,i)=><path d={d} key={i}/>)}</svg>
}
export function Mixer(){
 useLevels()
 const {project,commitEdl}=useStudio()
 const edl=project?.edl
 if(!edl)return null
 return <div className="mixer-scroll">{edl.tracks.map((track,index)=>{
   function update(values:Partial<typeof track>){
     if(edl)void commitEdl({...edl,tracks:edl.tracks.map(t=>t.id===track.id?{...t,...values}:t)})
   }
   const pct=Math.max(0,(track.gain_db+24)/36*100)
   return <section key={track.id} className={"channel-strip"+(track.mute||(!track.solo&&edl.tracks.some(t=>t.solo))?" quiet110":track.solo?" solo110":"")} style={{"--t-color":trackAccent(index)} as React.CSSProperties}>
   <div className="cs-head"><div className="cs-top-line"><span className="cs-dot"/><span className="cs-num tabular">{String(index+1).padStart(2,'0')}</span></div>
   <div className="cs-name" title={track.name}>{track.name}</div><div className="cs-input-tag">Estéreo · {edl.sample_rate/1000} kHz</div></div>
   <div className="cs-eq">
   {(['low_db','mid_db','high_db'] as const).map((key,i)=>{
     const value=track.dsp_chain?.eq_3band?.[key]??0
     const adjust=(n:number)=>update({dsp_chain:{...track.dsp_chain,bypass_all:false,eq_enabled:true,eq_3band:{...track.dsp_chain?.eq_3band,[key]:n}}})
     return <div key={key} className="eq-row"><div className="eq-label"><span>{['Graves','Médios','Agudos'][i]}</span><span className="tabular">{value.toFixed(1)} dB</span></div><input className="apple-slider" aria-label={key+" "+track.name} type="range" min={-12} max={12} step={0.5} key={value} defaultValue={value} onInput={e=>{e.currentTarget.previousElementSibling!.lastElementChild!.textContent=Number(e.currentTarget.value).toFixed(1)+' dB'}} onPointerUp={e=>adjust(+e.currentTarget.value)} onKeyUp={e=>adjust(+e.currentTarget.value)}/></div>
   })}</div>
   <div className="cs-pan-box"><div className="eq-label"><span>Pan</span><span>{track.pan.toFixed(2)}</span></div><input className="apple-slider cs-pan" aria-label={"Pan "+track.name} onInput={e=>e.currentTarget.previousElementSibling!.lastElementChild!.textContent=(+e.currentTarget.value).toFixed(2)} type="range" min="-1" max="1" step=".01" key={track.pan} defaultValue={track.pan} onPointerUp={e=>update({pan:+e.currentTarget.value})} onKeyUp={e=>update({pan:+e.currentTarget.value})}/></div>
   <div className="cs-fader-area"><div className="v-fader-wrap" title="Ganho · duplo clique para zerar" onDoubleClick={()=>update({gain_db:0})}>
   <div className="v-fader-fill" style={{height:pct+'%'}}/><div className="v-fader-cap" style={{bottom:'calc('+pct+'% - 8px)'}}/>
<input className="fader" type="range" aria-label={"Ganho "+track.name} min={Math.min(-24,track.gain_db)} max="12" step=".1" key={track.gain_db} defaultValue={track.gain_db} onInput={e=>{const el=e.currentTarget,p=(+el.value-Number(el.min))/(12-Number(el.min))*100; (el.previousElementSibling as HTMLElement).style.bottom='calc('+p+'% - 8px)';(el.parentElement!.firstElementChild as HTMLElement).style.height=p+'%';el.closest('section')!.querySelector('.cs-db')!.textContent=(+el.value).toFixed(1)+' dB'}} onPointerUp={e=>update({gain_db:+e.currentTarget.value})} onKeyUp={e=>update({gain_db:+e.currentTarget.value})}/>
   </div><Meters index={index}/></div>
   <div className="cs-footer"><span className="cs-db tabular">{track.gain_db.toFixed(1)} dB</span><div className="cs-ms-row">
   <button className={'ms-btn'+(track.mute?' mute-on':'')} aria-pressed={track.mute} onClick={()=>update({mute:!track.mute})}>M</button>
   <button className={'ms-btn'+(track.solo?' solo-on':'')} aria-pressed={track.solo} onClick={()=>update({solo:!track.solo})}>S</button></div></div></section>
 })}</div>
}
