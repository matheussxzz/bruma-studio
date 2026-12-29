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
