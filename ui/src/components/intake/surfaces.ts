/** Superfícies que o motor conhece (`SURFACES` em narrative.rs), na ordem da tela. */
export const SURFACES: [id: string, label: string][] = [
  ["telhado", "Telhado"], ["janela", "Janela"], ["barraca", "Barraca"], ["carro", "Carro"],
  ["asfalto", "Asfalto"], ["folhas", "Folhas e mata"], ["aberta", "Chuva aberta"],
];

/** A linha que leva a escolha até o motor, junto da descrição. */
export const surfaceLine = (surface?: string) => surface ? "Superfície da chuva: " + surface : "";

/** A força escrita no título vale mais que a calculada pelas palavras da narrativa. */
export function titleIntensity(title: string): "suave" | "equilibrada" | "intensa" | undefined {
  const text = title.normalize("NFD").replace(/[\u0300-\u036f]/g, "").toLowerCase();
  if (/\b(?:forte|fuerte|pesada|intensa|densa|cerrada|torrencial|temporal|aguaceiro|heavy|pouring)\b/.test(text)) return "intensa";
  if (/\b(?:moderada|moderate)\b/.test(text)) return "equilibrada";
  if (/\b(?:fraca|suave|fina|leve|miuda|garoa|ligera|llovizna|light|gentle|soft)\b/.test(text)) return "suave";
  if (/\b(?:constante|steady)\b/.test(text)) return "equilibrada";
  return undefined;
}
