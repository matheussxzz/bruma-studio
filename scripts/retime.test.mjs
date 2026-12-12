import {retimeLayers} from '../ui/src/components/intake/retimeLayers.ts'
import assert from 'node:assert/strict'
import test from 'node:test'

const map={duracao_total:"10:00:00",camadas:[{inicio:'02:00:00',fim:'10:00:00',automacao:[{tempo:'05:00:00',fade_min:10,volume_db:-3}]}]}
for(const h of [1,7,8,9,10]){
  test('Redistribuir o mapa para '+h+' h sem alterar a fonte',()=>{
    const res=retimeLayers(map,36000,h*3600)
    const layer=res.camadas[0]
    assert.equal(layer.fim,res.duracao_total)
    assert.equal(layer.inicio,new Date(h*720000).toISOString().slice(11,19))
    assert.equal(layer.automacao[0].fade_min,h)
    assert.equal(layer.automacao[0].tempo,new Date(h*1800000).toISOString().slice(11,19))
    assert.equal(map.camadas[0].inicio,'02:00:00')
  })
}

test('Origem fixa e rampa limitada ao converter dez para onze horas',()=>{
  const layer={inicio:'00:00:00',fim:'10:00:00',entrada:{fade_min:60},trechos:[{de:'00:00:00',ate:'10:00:00',origem:['00:00','00:20']}]}
  const adjusted=retimeLayers({camadas:[layer]},36000,39600).camadas[0]
  assert.equal(adjusted.trechos[0].ate,'11:00:00')
  assert.deepEqual(adjusted.trechos[0].origem,['00:00','00:20'])
  assert.equal(adjusted.entrada.fade_min,60)
  assert.equal(layer.trechos[0].ate,'10:00:00')
})
