/** "1 categoria", "3 categorias". */
export const plural = (n: number, one: string, many: string) => `${n.toLocaleString('pt-BR')} ${n === 1 ? one : many}`

/** Panorama igual em todo o app: "E 5%", "Centro", "D 5%". */
export function panLabel(pan: number) {
  const pct = Math.round(Math.abs(pan) * 100)
  return pct ? `${pan < 0 ? 'E' : 'D'} ${pct}%` : 'Centro'
}
