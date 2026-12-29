import {useStudio} from '../stores/studioStore'

/** Andamento da indexação do acervo: quantas gravações, qual agora e a barra. */
export function ScanStatus(){
 const progress=useStudio(s=>s.scanProgress)
 if(!progress)return null
 const {done,total,current}=progress
 return <div className="scan-status">
  <div role="status">{total?`Indexando ${done} de ${total} gravações · ${Math.round(done*100/total)}%`:done?`Procurando gravações… ${done} encontradas`:'Procurando gravações…'}</div>
  <progress aria-label="Indexação do acervo" {...(total?{value:done,max:total}:{})}/>
  <small title={current}>{current}</small>
 </div>
}
