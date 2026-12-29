import { useEffect, useRef, useState } from "react";
import { api } from "./ipc/api";
import type { LayerSuggestion } from "./ipc/types";
import { ClipInfo } from "./components/ClipBadge";
import { usePreviewSound } from "./ipc/usePreviewSound";
import "./components/intake/layerPreview.css";

/** Ideias de camadas novas: gravações do acervo que combinam com a cena e que o projeto ainda não toca. */
export function LayerIdeas({ busy, add }: { busy: boolean; add: (item: LayerSuggestion) => void }) {
  const [items, setItems] = useState<LayerSuggestion[]>();
  const [source, setSource] = useState("");
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState("");
  const seen = useRef<string[]>([]);
  const { playing, toggle, stop } = usePreviewSound(setError);
  async function load(useAi: boolean) {
    stop();
    setLoading(true);
    setError("");
    try {
      let result = await api.suggestLayers(seen.current, useAi);
      // Vistas todas, recomeça do início.
      if (!result.items.length && seen.current.length) { seen.current = []; result = await api.suggestLayers([], useAi); }
      seen.current.push(...result.items.map(item => item.clip_id));
      setItems(result.items);
      setSource(result.source);
    } catch (cause) { setError(String(cause)); }
    finally { setLoading(false); }
  }
  useEffect(() => { void load(false); }, []);

  return <section className="layer-ideas" aria-label="Sugestões para esta cena">
    <header><strong>Sugestões para esta cena</strong>{source && <small>{source === "Bruma" ? "Do seu acervo" : "Por " + source}</small>}</header>
    {loading ? <p role="status">Procurando sons que combinem…</p> : items && !items.length ? <p role="status">Nenhuma ideia nova do acervo para esta cena.</p>
      : items && <ul className="sound-list">{items.map(item => <li key={item.clip_id}>
        <button type="button" className="sound-play" aria-label={(playing === item.clip_id ? "Parar " : "Ouvir ") + item.name} onClick={() => void toggle(item.clip_id)}>{playing === item.clip_id ? "■" : "▶"}</button>
        <ClipInfo clipId={item.clip_id} title={item.filename}><b>{item.name}</b>{item.why}<small>{item.per_hour ? "Pontual, cerca de " + item.per_hour.toLocaleString("pt-BR") + " por hora" : "Contínua"} · {item.used_in ? "usada em " + item.used_in + (item.used_in > 1 ? " vídeos" : " vídeo") : "ainda não usada"}</small></ClipInfo>
        <button type="button" disabled={busy} onClick={() => { stop(); add(item); }}>Adicionar</button>
      </li>)}</ul>}
    {error && <p role="alert">{error}</p>}
    <div className="ideas"><button type="button" disabled={busy || loading} onClick={() => void load(false)}>Outras ideias</button>
      <button type="button" disabled={busy || loading} onClick={() => void load(true)}>Pedir ideias à IA</button></div>
  </section>;
}
