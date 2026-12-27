import type { SoundDescription } from "../../ipc/types"

type MapData = SoundDescription["layer_map"]
// Always derive from the original timebase so repeated changes don't accumulate rounding.
export function retimeLayers(map:MapData, source:number|undefined, duration:number):MapData {
  if (!map || !source || source === duration) return map
  const ratio = duration/source
  const clock = (n:number) => [Math.floor(n/3600),Math.floor(n/60)%60,n%60].map(x=>String(x).padStart(2,"0")).join(":")
  const scale = (s:string) => {
    if (!/^\d+:\d{2}:\d{2}$/.test(s)) return s
    const seconds=s.split(":").reduce((a,b)=>a*60+Number(b),0)
    return clock(Math.min(duration,Math.round(seconds*ratio)))
  }
  return {...map,duracao_total:clock(Math.round(duration)),camadas:map.camadas.map(layer=>({
    ...layer,inicio:layer.inicio&&scale(layer.inicio),fim:layer.fim&&scale(layer.fim),frequencia_eventos:layer.frequencia_eventos?.replace(/\d+:\d{2}:\d{2}/g,scale),
    trechos:layer.trechos?.map(t=>({...t,de:scale(t.de),ate:scale(t.ate)})),
    entrada:layer.entrada&&{...layer.entrada,fade_min:Math.min(60,layer.entrada.fade_min*ratio),precursor_antes_min:Math.min(60,(layer.entrada.precursor_antes_min??0)*ratio)},
    saida:layer.saida&&{...layer.saida,fade_min:Math.min(60,layer.saida.fade_min*ratio)},
    automacao:layer.automacao?.map(point=>({...point,tempo:scale(point.tempo),fade_min:point.fade_min*ratio}))
  }))}
}
