import test from 'node:test'
import assert from 'node:assert/strict'
import { isTyping } from '../src/deskKeys.ts'
import { ACTIONS, actionFor, comboOf, keysOf, remap, resetKeys } from '../src/shortcuts.ts'

globalThis.localStorage ??= { data: {}, getItem(k) { return this.data[k] ?? null }, setItem(k, v) { this.data[k] = String(v) }, removeItem(k) { delete this.data[k] } }
const event = (key, mods = {}) => ({ key, ctrlKey: false, metaKey: false, altKey: false, shiftKey: false, ...mods })
const ctrl = { ctrlKey: true }, shift = { shiftKey: true }, alt = { altKey: true }

test('cada atalho anunciado no editor faz o que promete', () => {
  for (const [key, mods, action] of [
    ['ArrowLeft', {}, 'back'], ['ArrowRight', {}, 'forward'], ['ArrowLeft', shift, 'backMinute'], ['ArrowRight', shift, 'forwardMinute'],
    ['Home', {}, 'start'], ['End', {}, 'end'], ['1', ctrl, 'tabDirector'], ['2', ctrl, 'tabInspector'], ['3', ctrl, 'tabReport'], ['4', ctrl, 'tabTeam'],
    ['a', ctrl, 'selectAll'], ['A', { ...ctrl, ...shift }, 'deselect'], ['Escape', {}, 'deselect'], ['y', ctrl, 'redo'], ['Z', { ...ctrl, ...shift }, 'redo'], ['z', ctrl, 'undo'],
    ['j', {}, 'shuttleBack'], ['k', {}, 'shuttleStop'], ['l', {}, 'shuttleForward'], ['l', ctrl, 'loop'], [' ', {}, 'play'], [' ', shift, 'playSelection'],
    ['m', {}, 'marker'], ['M', {}, 'marker'], ['[', ctrl, 'previousMark'], [']', ctrl, 'nextMark'], ['ArrowLeft', alt, 'nudgeLeft'], ['ArrowRight', alt, 'nudgeRight'],
    ['Delete', {}, 'delete'], ['Delete', shift, 'rippleDelete'], ['t', {}, 'tool'], ['s', {}, 'snap'], ['F1', {}, 'help'], ['?', shift, 'help'], ['+', shift, 'zoomIn'], ['z', { metaKey: true }, 'undo'],
  ]) assert.equal(actionFor(event(key, mods)), action, key + JSON.stringify(mods))
  for (const [key, mods] of [['1', {}], ['5', ctrl], ['ArrowRight', ctrl], ['Shift', shift]]) assert.equal(actionFor(event(key, mods)), undefined, key)
})

test('nenhuma tecla tem dois donos, e trocar uma tecla fica salvo', () => {
  const keys = Object.keys(ACTIONS).flatMap(id => keysOf(id))
  assert.equal(new Set(keys).size, keys.length)
  assert.throws(() => remap('marker', 'Ctrl+Z'), /já é usada/)
  remap('marker', 'Q')
  assert.equal(actionFor(event('q')), 'marker')
  assert.equal(actionFor(event('m')), undefined)
  assert.equal(JSON.parse(localStorage.getItem('bruma.shortcuts')).marker, 'Q')
  resetKeys()
  assert.equal(actionFor(event('m')), 'marker')
  assert.equal(comboOf(event('Control', ctrl)), undefined)
})

test('depois de mexer num controle, só campo de texto segura os atalhos', () => {
  const el = (tagName, type, role) => ({ tagName, type, closest: q => (tagName === 'TEXTAREA' || role === 'textbox') && /textarea/.test(q) ? {} : null, matches: () => false })
  for (const control of [el('BUTTON'), el('INPUT', 'range'), el('INPUT', 'checkbox'), el('DIV'), el('SELECT'), null]) assert.equal(isTyping(control), false)
  for (const field of [el('INPUT', 'text'), el('INPUT', 'number'), el('INPUT', 'search'), el('TEXTAREA'), el('DIV', '', 'textbox'), { ...el('DIV'), isContentEditable: true }]) assert.equal(isTyping(field), true)
})
