export const MIN_GAIN_DB = -48
export const MAX_GAIN_DB = 12

export function parseGain(text: string): number | undefined {
  const raw = text.trim().replace(',', '.')
  if (!/^[+-]?(?:\d+(?:\.\d*)?|\.\d+)$/.test(raw)) return
  const n = Number(raw)
  if (n < MIN_GAIN_DB || n > MAX_GAIN_DB) return
  return Math.sign(n) * Math.round(Math.abs(n) * 10) / 10
}

export function gainPercent(db: number) {
  return 100 * (Math.min(MAX_GAIN_DB, Math.max(MIN_GAIN_DB, db)) - MIN_GAIN_DB) / (MAX_GAIN_DB - MIN_GAIN_DB)
}

export const gainLabel = (db: number) => {
  const rounded = Number(db.toFixed(1))
  return (rounded > 0 ? '+' : '') + rounded.toFixed(1)
}
