/** Abas do painel lateral, na ordem de Ctrl+1 a Ctrl+4. */
export const DOCK_TABS = ['chat', 'inspector', 'report', 'team'] as const
export const DOCK_LABELS = { chat: 'Diretor', inspector: 'Manual', report: 'Relatório', team: 'Equipe' }

/** Só campos de texto seguram o teclado. Botões, deslizantes e listas fechadas deixam os atalhos passarem. */
export function isTyping(target: EventTarget | null) {
  const el = target as HTMLElement | null
  if (!el?.closest) return false
  if (el.isContentEditable || el.closest('textarea,[role=textbox]')) return true
  if (el.tagName === 'SELECT') { try { return el.matches(':open') } catch { return false } }
  return el.tagName === 'INPUT' && !['range', 'checkbox', 'radio', 'button', 'submit', 'color'].includes((el as HTMLInputElement).type)
}

type Press = Pick<KeyboardEvent, 'key' | 'ctrlKey' | 'metaKey' | 'altKey' | 'shiftKey'>
/** O que a tecla faz no editor: `by` anda a agulha em segundos, `tab` abre uma aba e `{}` volta ao início. */
export function deskKey(e: Press): { by?: number; tab?: typeof DOCK_TABS[number] } | undefined {
  // Alt + seta continua sendo o ajuste fino do clipe, na timeline.
  if (e.altKey) return
  if (e.ctrlKey || e.metaKey) {
    const tab = e.shiftKey ? undefined : DOCK_TABS[Number(e.key) - 1]
    return tab && { tab }
  }
  if (e.key === 'Home') return {}
  if (e.key === 'ArrowLeft' || e.key === 'ArrowRight') return { by: (e.shiftKey ? 60 : 10) * (e.key === 'ArrowLeft' ? -1 : 1) }
}
