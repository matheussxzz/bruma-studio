const TRACK_COLORS = [
  "#41c5a6", "#ac8af2", "#e3bb41", "#38b9e1",
  "#d96bdf", "#9ac952", "#63a6f7", "#eb73a9",
  "#53c47a", "#777af1", "#f49a53", "#ef7371",
  "#73c9db", "#c49cdc", "#c3aa73", "#91a8c5",
];

export function trackAccent(index: number): string {
  return TRACK_COLORS[Math.max(index, 0) % TRACK_COLORS.length];
}
