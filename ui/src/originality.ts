import type { OriginalityReport } from './ipc/types'

/** Só reprovação impede a exportação. Relatórios antigos não têm `blocks`. */
export const isBlocked = (r: OriginalityReport) => r.blocks ?? !r.approved

export function verdictLabel(r: OriginalityReport) {
  if (r.verdict === 'sem_historico') return 'Sem histórico publicado para comparar'
  if (r.verdict === 'alerta') return 'Alerta'
  return r.approved ? 'Aprovada' : 'Reprovada'
}
