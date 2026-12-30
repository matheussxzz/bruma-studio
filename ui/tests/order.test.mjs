import test from 'node:test'
import assert from 'node:assert/strict'
import {ordered} from '../src/ipc/order.ts'

test('comandos esperam a gravação pendente, mesmo quando ela falha',async()=>{
  const log=[],open=[]
  const call=ordered(cmd=>new Promise((ok,no)=>{log.push(cmd);open.push({ok,no})}))
  const turn=()=>new Promise(r=>setTimeout(r))
  call('ler');call('ler')
  assert.equal(log.length,2,'sem gravação, nada espera')
  const save=call('save_edl');call('undo_edl');call('undo_edl');call('exportar')
  assert.deepEqual(log.slice(2),['save_edl'])
  open[2].no(new Error('falhou'));await assert.rejects(save);await turn()
  assert.deepEqual(log.slice(3),['undo_edl'])
  open[3].ok();await turn();assert.equal(log.length,5)
  open[4].ok();await turn();assert.equal(log[5],'exportar')
  call('ler');assert.equal(log[6],'ler','a fila esvazia')
})
