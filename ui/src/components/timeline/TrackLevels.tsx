import {useRef, useState, type ReactNode} from 'react'
import type {Track} from '../../ipc/types'
import {previewMix, useStudio} from '../../stores/studioStore'
import {gainLabel, gainPercent, parseGain, MIN_GAIN_DB, MAX_GAIN_DB} from './levels'

type Props = {track:Track; onError:(message:string)=>void}

// During the gesture only this control and the native mixer need updates.
// Always merge against the current project to preserve edits on adjacent tracks.
function useLevel({track,onError}:Props, field:'gain_db'|'pan'){
  const [draft,setDraft]=useState<number>()
  const pending=useRef<number|undefined>(undefined)
  const value=draft??track[field]

  function apply(n:number, save:boolean) {
    const state=useStudio.getState()
    const edl=state.project?.edl
    if(!edl||(!save&&!state.isPlaying))return
    const current=edl.tracks.find(t=>t.id===track.id)
    if(!current)return
    if(save&&current[field]===n){
      previewMix(edl)
      return
    }
    const next={...edl,tracks:edl.tracks.map(t=>t===current?{...t,[field]:n}:t)}
    if(save)void state.commitEdl(next).catch(e=>onError(String(e)))
    else previewMix(next)
  }
  function finish(){
    const n=pending.current
    if(n===undefined)return
    pending.current=undefined
    setDraft(undefined)
    apply(n,true)
  }
  function cancel(){
    pending.current=undefined
    setDraft(undefined)
    const edl=useStudio.getState().project?.edl
    if(edl)previewMix(edl)
  }
  return {value,save:(n:number)=>apply(n,true),events:{
    value,
    onChange:(event:React.ChangeEvent<HTMLInputElement>)=>{
      const n=event.currentTarget.valueAsNumber
      pending.current=n
      setDraft(n)
      apply(n,false)
    },
    onPointerUp:finish,onLostPointerCapture:finish,onPointerCancel:cancel,
    onKeyUp:finish,onBlur:finish,
    onKeyDown:(event:React.KeyboardEvent<HTMLInputElement>)=>{
      if(event.key==='Escape'){event.preventDefault();cancel()}
    }
  }}
}

export function TrackGain(props:Props & {meter?:ReactNode; children?:ReactNode}){
  const {track, meter, children, onError}=props
  const vertical=!!meter
  const {value,events,save}=useLevel(props,'gain_db')
  const [edit,setEdit]=useState<string>()
  const abandon=useRef(false)
  const label=gainLabel(value)
  const title='Ganho da faixa '+track.name
  const percent=gainPercent(value)
  const slider=<input type="range" className={vertical?'fader':'apple-slider th-gain-slider'}
    min={MIN_GAIN_DB} max={MAX_GAIN_DB} step={0.1} aria-label={title}
    aria-valuetext={label+' dB'} title={title+' · '+label+' dB'} {...events}/>
  const field=<label onClick={e=>e.stopPropagation()} className={(vertical?'cs-db':'th-readout')+' gain-field tabular'}
    title="Digite de −48 a +12 dB. Enter confirma, Esc cancela.">
    <input type="text" inputMode="decimal" aria-label={'Ganho em dB de '+track.name}
      value={edit??label} maxLength={8} spellCheck={false}
      onFocus={e=>{abandon.current=false;setEdit(label);e.currentTarget.select()}}
      onChange={e=>setEdit(e.target.value)}
      onKeyDown={e=>{
        if(e.key==='Escape'||e.key==='Enter'){
          e.preventDefault()
          abandon.current=e.key==='Escape'
          e.currentTarget.blur()
        }
      }}
      onBlur={e=>{
        const text=e.currentTarget.value
        setEdit(undefined)
        if(abandon.current||text===label)return
        const n=parseGain(text)
        if(n===undefined)onError('Ganho inválido. Digite um valor entre −48 e +12 dB.')
        else save(n)
      }}/>
    <span>dB</span>
  </label>
  if(!vertical)return <>{slider}{field}</>
  return <>
    <div className="cs-fader-area">
      <div className="v-fader-wrap" title="Ganho · duplo clique para zerar" onDoubleClick={()=>save(0)}>
        <div className="v-fader-fill" style={{height:percent+'%'}}/>
        <div className="v-fader-cap" style={{bottom:'calc('+percent+'% - '+(percent*.04)+'px)'}}/>
        {slider}
      </div>{meter}
    </div>
    <div className="cs-footer">{field}{children}</div>
  </>
}

export function TrackPan(props:Props & {mixer?:boolean}){
  const {value,events}=useLevel(props,'pan')
  const pos=value?(value<0?'E':'D')+Math.round(Math.abs(value)*100):'C'
  const slider=<input type="range" min="-1" max="1" step=".01"
    className={'apple-slider '+(props.mixer?'cs-pan':'th-pan-slider')}
    aria-label={'Pan da faixa '+props.track.name} aria-valuetext={pos}
    title={'Panorama · '+pos} {...events}/>
  return props.mixer
    ? <div className="cs-pan-box"><div className="eq-label"><span>Pan</span><span>{pos}</span></div>{slider}</div>
    : <div className="th-pan-wrap">{slider}<span className="th-pan-val tabular">{pos}</span></div>
}
