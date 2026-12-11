import type { SensationId } from "../../ipc/types";
import type { IconName } from "../apple/Icon";

interface SensationCardMeta {
  id: SensationId;
  label: string;
  icon: IconName;
  color: string;
  note: string;
  targetLufs: string;
}

// As cores das sensações vivem só no ponto ao lado do nome: o resto da interface é neutro.
export const SENSATIONS: SensationCardMeta[] = [
  { id: "dormir_profundo", label: "Dormir profundo", icon: "moon", color: "#7d8cf0", note: "Indução lenta de 40 min, sem picos, agudos macios", targetLufs: "−19.5 LUFS" },
  { id: "relaxar", label: "Relaxar", icon: "waves", color: "#5fb3c8", note: "Respiração orgânica, equilíbrio acolhedor", targetLufs: "−18.0 LUFS" },
  { id: "acalmar", label: "Acalmar", icon: "feather", color: "#6dbf8b", note: "Crossfades longos, nenhum sobressalto", targetLufs: "−18.8 LUFS" },
  { id: "foco", label: "Foco e estudo", icon: "focus", color: "#5b9cf0", note: "Presença limpa que mascara distrações", targetLufs: "−16.5 LUFS" },
  { id: "meditar", label: "Meditar", icon: "circle-dot", color: "#a99be0", note: "Espaço sereno e profundidade natural", targetLufs: "−18.5 LUFS" },
  { id: "tempestade", label: "Tempestade", icon: "storm", color: "#e0a458", note: "Rajadas de vento e trovões com impacto", targetLufs: "−15.5 LUFS" },
];

