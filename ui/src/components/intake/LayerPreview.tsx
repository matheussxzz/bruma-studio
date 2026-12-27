import { useEffect, useEffectEvent, useState } from "react";
import { api } from "../../ipc/api";
import type { ScenePreview } from "../../ipc/types";
import { SURFACES } from "./surfaces";
import "./layerPreview.css";

const NAMES: Record<string, string> = {
  chuva_forte: "chuva forte", chuva_suave: "chuva suave", trovao: "trovões", vento: "vento", lareira: "lareira", grilos: "grilos",
  floresta: "floresta", carro: "carros", sirene: "sirenes", agua: "riacho", mar: "mar", telhado: "telhado", barraca: "barraca",
};
const seconds = (time?: string) => (time ?? "0").split(":").reduce((total, part) => total * 60 + Number(part), 0);
const short = (time?: string) => (time ?? "").replace(/^0(\d:)/, "$1").replace(/:\d\d$/, "").replace(":", "h");
const named = (items: string[]) => items.filter(item => NAMES[item]).map(item => NAMES[item]);

/** Antes de gerar: o que o motor entendeu do texto e quais camadas vai montar. */
export function LayerPreview({ title, text, describe, durationSec, planned }: {
  title: string; text: string; describe: () => Promise<string>; durationSec: number; planned?: NonNullable<ScenePreview["layer_map"]>["camadas"];
}) {
  const [preview, setPreview] = useState<ScenePreview>();
  const [channel, setChannel] = useState(0);
  const empty = !title.trim() && !text.trim();
  const latestDescription = useEffectEvent(describe);
  useEffect(() => {
    const changed = () => setChannel(count => count + 1);
    window.addEventListener("channel-change", changed);
    return () => window.removeEventListener("channel-change", changed);
  }, []);
  useEffect(() => {
    if (empty) { setPreview(undefined); return; }
    let stale = false;
    const timer = window.setTimeout(() => {
      latestDescription().then(description => api.previewLayers({ title, description, durationSec })).then(next => { if (!stale) setPreview(next); })
        .catch(() => { if (!stale) setPreview(undefined); });
    }, 350);
    return () => { stale = true; window.clearTimeout(timer); };
  }, [title, text, durationSec, empty, channel]);

  if (empty || !preview) return null;
  const layers = planned ?? preview.layer_map?.camadas;
  const included = named(preview.included), excluded = named(preview.excluded);
  return <section className="layer-preview" aria-label="Prévia das camadas">
    <header><strong>O que vai tocar</strong><small>{planned ? "Mapa da IA" : layers ? "Montado pela narrativa" : "Modelo do estúdio"}</small></header>
    <p className="layer-preview-base">Base: {SURFACES.find(([id]) => id === preview.surface)?.[1].toLowerCase() ?? "chuva natural"}</p>
    {(included.length > 0 || excluded.length > 0) && <p className="layer-preview-tags">
      {included.map(name => <span key={"+" + name}>{name}</span>)}
      {excluded.map(name => <span key={"-" + name} data-out="">sem {name}</span>)}
    </p>}
    {layers ? <ol>{layers.map((layer, i) => {
      const from = seconds(layer.inicio), to = layer.fim ? seconds(layer.fim) : durationSec;
      const event = layer.tipo === "evento";
      return <li key={i}>
        <span title={layer.som}>{layer.som}</span>
        <small>{event ? "evento" : layer.distancia ?? ""} · {short(layer.inicio) || "0h00"} a {short(layer.fim)}</small>
        <i aria-hidden="true"><b data-event={event || undefined} style={{ left: 100 * from / durationSec + "%", width: Math.max(1, 100 * (to - from) / durationSec) + "%" }} /></i>
      </li>;
    })}</ol> : <p className="layer-preview-hint">Sem atos com horário, o motor monta base, corpo e preenchimento. Para comandar cada camada, escreva
      “00:00:00 a 02:00:00 · Nome” e, abaixo, “Perto — …” e “Ao fundo — …”.</p>}
  </section>;
}
