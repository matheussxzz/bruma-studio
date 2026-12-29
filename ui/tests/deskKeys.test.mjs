import test from 'node:test'
import assert from 'node:assert/strict'
import { deskKey, isTyping } from '../src/deskKeys.ts'

const press = (key, mods = {}) => deskKey({ key, ctrlKey: false, metaKey: false, altKey: false, shiftKey: false, ...mods })

test('cada atalho anunciado no editor faz o que promete', () => {
  assert.deepEqual(press('ArrowLeft'), { by: -10 })
  assert.deepEqual(press('ArrowRight'), { by: 10 })
  assert.deepEqual(press('ArrowLeft', { shiftKey: true }), { by: -60 })
  assert.deepEqual(press('ArrowRight', { shiftKey: true }), { by: 60 })
  assert.deepEqual(press('Home'), {})
  assert.deepEqual(['1', '2', '3', '4'].map(key => press(key, { ctrlKey: true })?.tab), ['chat', 'inspector', 'report', 'team'])
})

test('Alt + seta, números soltos e outras teclas ficam para quem já as usa', () => {
  for (const [key, mods] of [['ArrowLeft', { altKey: true }], ['ArrowRight', { ctrlKey: true }], ['1'], ['5', { ctrlKey: true }], ['0', { ctrlKey: true }], [' '], ['a', { ctrlKey: true }]])
    assert.equal(press(key, mods), undefined, key)
})

test('depois de mexer num controle, só campo de texto segura os atalhos', () => {
  const el = (tagName, type, role) => ({ tagName, type, closest: q => (tagName === 'TEXTAREA' || role === 'textbox') && /textarea/.test(q) ? {} : null, matches: () => false })
  for (const control of [el('BUTTON'), el('INPUT', 'range'), el('INPUT', 'checkbox'), el('DIV'), el('SELECT'), null]) assert.equal(isTyping(control), false)
  for (const field of [el('INPUT', 'text'), el('INPUT', 'number'), el('INPUT', 'search'), el('TEXTAREA'), el('DIV', '', 'textbox'), { ...el('DIV'), isContentEditable: true }]) assert.equal(isTyping(field), true)
})
