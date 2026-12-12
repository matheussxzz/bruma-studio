// Nome da gravação em português para a timeline. A IA traduz (comando translate_clip_names) e
// este glossário dá um rótulo legível na hora, enquanto a tradução não chega ou sem IA.

const SOUNDS: Record<string, string> = {
  rain: "chuva", rainfall: "chuva", raining: "chuva", rainstorm: "temporal", storm: "tempestade",
  thunder: "trovão", thunderstorm: "tempestade com trovões", lightning: "raio", wind: "vento", gust: "rajada",
  drops: "gotas", droplets: "gotas", drop: "gota", drip: "goteira", dripping: "goteira", drizzle: "garoa",
  stream: "riacho", creek: "riacho", river: "rio", water: "água", waterfall: "cachoeira", waves: "ondas",
  birds: "pássaros", bird: "pássaro", crickets: "grilos", frogs: "sapos", fire: "fogo", fireplace: "lareira",
  ambience: "ambiente", ambient: "ambiente", traffic: "trânsito", hail: "granizo", downpour: "aguaceiro",
};
const QUALITIES: Record<string, string> = {
  heavy: "forte", hard: "forte", light: "leve", soft: "suave", gentle: "suave", steady: "contínua",
  distant: "distante", close: "próxima", strong: "forte", calm: "calma", night: "noturna", interior: "interna",
  rainint: "interna", int: "interna", ext: "externa", exterior: "externa", fat: "grossa", big: "grossas", small: "finas",
};
const PLACES: Record<string, string> = {
  window: "na janela", windows: "nas janelas", roof: "no telhado", tent: "na barraca", car: "no carro",
  windshield: "no para-brisa", forest: "na floresta", jungle: "na mata", porch: "na varanda", glass: "no vidro",
  tin: "no zinco", metal: "no metal", tarp: "na lona", umbrella: "no guarda-chuva", leaves: "nas folhas",
  puddle: "na poça", puddles: "nas poças", street: "na rua", city: "na cidade", cabin: "na cabana",
  house: "na casa", gutter: "na calha", sill: "no peitoril", pavement: "no asfalto", wood: "na madeira",
  garden: "no jardim", field: "no campo", lake: "no lago", sea: "no mar", stereos: "", stereo: "",
};
const SKIP = new Set(["of", "a", "an", "the", "on", "in", "at", "hitting", "falling", "fall", "with", "and", "sfx",
  "wav", "mp3", "flac", "loop", "seamless", "usado", "fx", "recording", "sound", "sounds"]);

export function cleanClipName(filename: string): string {
  return filename.replace(/^\(USADO\)\s*/i, "").replace(/\.(wav|mp3|flac|ogg|aif+)$/i, "")
    .replace(/^\d[\d-]*[-_ ]/, "").replace(/[-_]+/g, " ").replace(/\s+/g, " ").trim();
}

export function localClipLabel(filename: string): string {
  const words = cleanClipName(filename).toLowerCase().split(" ").filter(word => word && !/\d/.test(word) && !SKIP.has(word));
  const sound = words.map(word => SOUNDS[word]).find(Boolean);
  if (!sound) return cleanClipName(filename) || filename;
  const quality = words.map(word => QUALITIES[word]).filter(Boolean).slice(0, 1);
  const place = [...new Set(words.map(word => PLACES[word]).filter(Boolean))].slice(0, 1);
  const text = [sound, ...quality, ...place].join(" ");
  return text.charAt(0).toUpperCase() + text.slice(1);
}
