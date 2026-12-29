/** Relógio como o do Audition: 0:03.098 ou 1:02:03.098. */
export function fmtClock(sec: number): string {
  const ms = Math.max(0, Math.round(sec * 1000));
  const h = Math.floor(ms / 3600000), m = Math.floor(ms / 60000) % 60, s = Math.floor(ms / 1000) % 60;
  const tail = `${String(s).padStart(2, "0")}.${String(ms % 1000).padStart(3, "0")}`;
  return h ? `${h}:${String(m).padStart(2, "0")}:${tail}` : `${m}:${tail}`;
}
/** Aceita segundos, m:ss e h:mm:ss, com ponto ou vírgula. */
export function parseClock(text: string): number | undefined {
  const parts = text.trim().replace(",", ".").split(":");
  if (parts.length > 3 || parts.some(p => !/^\d+(\.\d+)?$/.test(p))) return;
  return parts.reduce((total, part) => total * 60 + Number(part), 0);
}
