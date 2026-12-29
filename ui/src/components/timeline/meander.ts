/** Respiração orgânica em dB (±1,5), a mesma conta de `dsp::meander_db` no motor. */
export function meanderDb(projectId: string, trackId: string, timeSec: number): number {
  let hash = 2166136261;
  for (const byte of new TextEncoder().encode(projectId + ":" + trackId)) hash = Math.imul(hash ^ byte, 16777619) >>> 0;
  const a = (hash & 0xffff) / 65536, b = (hash >>> 16) / 65536;
  return 0.9 * Math.sin(2 * Math.PI * (timeSec / (360 + 300 * a) + b)) + 0.6 * Math.sin(2 * Math.PI * (timeSec / (660 + 420 * b) + a));
}
