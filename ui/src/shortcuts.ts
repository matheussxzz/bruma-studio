/** Todos os atalhos do editor. A tela de atalhos, os ouvintes e os testes leem esta lista. */
export const ACTIONS = {
  play: ['Tocar ou pausar', 'Escuta', 'Space'],
  playSelection: ['Tocar a partir da seleção', 'Escuta', 'Shift+Space'],
  shuttleBack: ['Voltar tocando (repita: 2× e 4×)', 'Escuta', 'J'],
  shuttleStop: ['Pausar', 'Escuta', 'K'],
  shuttleForward: ['Avançar tocando (repita: 2× e 4×)', 'Escuta', 'L'],
  loop: ['Repetir a seleção em loop', 'Escuta', 'Ctrl+L'],
  start: ['Ir ao início', 'Agulha', 'Home'],
  end: ['Ir ao fim', 'Agulha', 'End'],
  back: ['Voltar 10 segundos', 'Agulha', 'ArrowLeft'],
  forward: ['Avançar 10 segundos', 'Agulha', 'ArrowRight'],
  backMinute: ['Voltar 1 minuto', 'Agulha', 'Shift+ArrowLeft'],
  forwardMinute: ['Avançar 1 minuto', 'Agulha', 'Shift+ArrowRight'],
  marker: ['Criar marcador na agulha', 'Marcadores', 'M'],
  previousMark: ['Marcador ou ato anterior', 'Marcadores', 'Ctrl+['],
  nextMark: ['Próximo marcador ou ato', 'Marcadores', 'Ctrl+]'],
  nudgeLeft: ['Mover o clipe 1 s para trás (sem seleção: marcador anterior)', 'Marcadores', 'Alt+ArrowLeft'],
  nudgeRight: ['Mover o clipe 1 s para a frente (sem seleção: próximo marcador)', 'Marcadores', 'Alt+ArrowRight'],
  nudgeLeftFine: ['Mover o clipe 0,1 s para trás', 'Edição', 'Alt+Shift+ArrowLeft'],
  nudgeRightFine: ['Mover o clipe 0,1 s para a frente', 'Edição', 'Alt+Shift+ArrowRight'],
  undo: ['Desfazer', 'Edição', 'Ctrl+Z'],
  redo: ['Refazer', 'Edição', 'Ctrl+Y', 'Ctrl+Shift+Z'],
  copy: ['Copiar clipes ou intervalo', 'Edição', 'Ctrl+C'],
  cut: ['Recortar clipes ou intervalo', 'Edição', 'Ctrl+X'],
  paste: ['Colar na agulha', 'Edição', 'Ctrl+V'],
  duplicate: ['Duplicar clipe', 'Edição', 'Ctrl+D'],
  split: ['Dividir na agulha', 'Edição', 'Ctrl+K'],
  delete: ['Apagar', 'Edição', 'Delete', 'Backspace'],
  rippleDelete: ['Apagar e puxar o que vem depois', 'Edição', 'Shift+Delete', 'Shift+Backspace'],
  selectAll: ['Selecionar todos os clipes', 'Seleção', 'Ctrl+A'],
  deselect: ['Tirar a seleção', 'Seleção', 'Ctrl+Shift+A', 'Escape'],
  tool: ['Trocar entre Mover e Tempo', 'Seleção', 'T'],
  snap: ['Ligar ou desligar o encaixe', 'Seleção', 'S'],
  zoomIn: ['Aproximar', 'Tela', 'Plus', '='],
  zoomOut: ['Afastar', 'Tela', '-', '−'],
  tabDirector: ['Abrir Diretor', 'Tela', 'Ctrl+1'],
  tabInspector: ['Abrir Manual', 'Tela', 'Ctrl+2'],
  tabReport: ['Abrir Relatório', 'Tela', 'Ctrl+3'],
  tabTeam: ['Abrir Equipe', 'Tela', 'Ctrl+4'],
  export: ['Exportar', 'Tela', 'Ctrl+E'],
  settings: ['Ajustes', 'Tela', 'Ctrl+,'],
  help: ['Mostrar os atalhos', 'Tela', 'F1', '?'],
} satisfies Record<string, [label: string, group: string, ...keys: string[]]>
export type Action = keyof typeof ACTIONS
export type Custom = Partial<Record<Action, string>>

type Press = Pick<KeyboardEvent, 'key' | 'ctrlKey' | 'metaKey' | 'altKey' | 'shiftKey'>
/** Nome da combinação. Só Ctrl, Alt e Shift sozinhos não formam uma. */
export function comboOf(e: Press): string | undefined {
  if (['Control', 'Shift', 'Alt', 'Meta', 'AltGraph', 'Dead', 'Process', 'Unidentified'].includes(e.key)) return
  const key = e.key === ' ' ? 'Space' : e.key === '+' ? 'Plus' : e.key.length === 1 ? e.key.toUpperCase() : e.key
  // Em sinais o Shift já faz parte da tecla ("?" é Shift+/ em alguns teclados).
  const shift = e.shiftKey && (e.key.length > 1 || e.key === ' ' || /[\p{L}\d]/u.test(e.key))
  return [(e.ctrlKey || e.metaKey) && 'Ctrl', e.altKey && 'Alt', shift && 'Shift', key].filter(Boolean).join('+')
}

const STORE = 'bruma.shortcuts'
let custom: Custom | undefined
export function customKeys(): Custom {
  if (!custom) try {
    const saved = JSON.parse(localStorage.getItem(STORE) ?? '{}') as Record<string, unknown>
    custom = Object.fromEntries(Object.entries(saved).filter(([id, key]) => id in ACTIONS && typeof key === 'string'))
  } catch { custom = {} }
  return custom!
}
export const keysOf = (id: Action, own = customKeys()): string[] => own[id] ? [own[id]] : ACTIONS[id].slice(2)
export const actionFor = (e: Press, own = customKeys()): Action | undefined => {
  const combo = comboOf(e)
  return combo ? (Object.keys(ACTIONS) as Action[]).find(id => keysOf(id, own).includes(combo)) : undefined
}
/** Troca a tecla de uma ação; sem `combo`, volta ao padrão. Recusa uma tecla que já tem dono. */
export function remap(id: Action, combo?: string) {
  const { [id]: _, ...rest } = customKeys(), next: Custom = combo ? { ...rest, [id]: combo } : rest
  const taken = keysOf(id, next).flatMap(key => (Object.keys(ACTIONS) as Action[]).filter(other => other !== id && keysOf(other, next).includes(key)))[0]
  if (taken) throw new Error(`Essa tecla já é usada em “${ACTIONS[taken][0]}”.`)
  custom = next
  localStorage.setItem(STORE, JSON.stringify(next))
}
export function resetKeys() { custom = {}; localStorage.removeItem(STORE) }

const NAMES: Record<string, string> = { Space: 'Espaço', ArrowLeft: '←', ArrowRight: '→', ArrowUp: '↑', ArrowDown: '↓', Plus: '+', Delete: 'Del', Escape: 'Esc' }
export const showKey = (combo: string) => combo.split('+').map(part => NAMES[part] ?? part).join(' + ')
