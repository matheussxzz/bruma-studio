import { useEffect, useState, type ReactNode } from "react";
import { api } from "../ipc/api";
import type { ClipDiagnosis } from "../ipc/types";
import "./clipBadge.css";

const clock = (sec: number) => Math.floor(sec / 60) + ":" + String(Math.floor(sec % 60)).padStart(2, "0");
const times = (n: number) => n === 0 ? "nunca tocou" : n === 1 ? "já tocou em 1 vídeo" : `já tocou em ${n} vídeos`;

/** Selo de qualidade de uma gravação: volume, chiado, estalos, trecho limpo e uso no canal. */
export function ClipBadge({ clipId, library = false }: { clipId: string; library?: boolean }) {
  const [found, setFound] = useState<ClipDiagnosis>();
  const [error, setError] = useState("");
  const [channel, setChannel] = useState(0);
  useEffect(() => {
    const refresh = () => setChannel(n => n + 1);
    window.addEventListener("channel-change", refresh);
    return () => window.removeEventListener("channel-change", refresh);
  }, []);
  useEffect(() => {
    let live = true;
    setFound(undefined); setError("");
    api.diagnoseClip(clipId, library).then(result => { if (live) setFound(result); }, cause => { if (live) setError(String(cause)); });
    return () => { live = false; };
  }, [clipId, library, channel]);
  return <div className="clip-badge" role="status" aria-label="Diagnóstico do clipe">
    {error ? <i data-warn>Sem diagnóstico: {error}</i> : !found ? <i>Lendo o diagnóstico…</i> : <>
      <i>{found.lufs.toFixed(1).replace(".", ",")} LUFS</i>
      <i data-warn={found.hiss || undefined}>{found.air_db == null ? "Chiado sem análise" : found.hiss ? "Chiado alto" : "Sem chiado"}</i>
      <i data-warn={!!found.clicks || undefined}>{found.clicks == null ? "Estalos sem análise" : found.clicks ? "Estalos detectados" : "Sem estalos"}</i>
      <i>{found.clean_zone ? `Trecho limpo ${clock(found.clean_zone[0])} a ${clock(found.clean_zone[1])}` : "Trecho limpo sem análise"}</i>
      <i data-warn={found.plays_in_channel > 0 || undefined}>{found.channel}: {times(found.plays_in_channel)}</i>
    </>}
  </div>;
}

/** Nome de uma gravação do acervo: clicar abre o diagnóstico dela. */
export function ClipInfo({ clipId, title, children }: { clipId: string; title?: string; children: ReactNode }) {
  const [open, setOpen] = useState(false);
  return <details className="clip-info" onToggle={event => setOpen(event.currentTarget.open)}>
    <summary title={title}>{children}</summary>
    {open && <ClipBadge clipId={clipId} library />}
  </details>;
}

type Recording = Awaited<ReturnType<typeof api.listLibrary>>[number];
const SHOWN = 40;
/** Gravações do acervo que combinam com a busca. */
export function VaultSounds({ term, normalize }: { term: string; normalize: (text: string) => string }) {
  const [all, setAll] = useState<Recording[]>();
  const [error, setError] = useState("");
  useEffect(() => { api.listLibrary().then(setAll, cause => setError(String(cause))); }, []);
  if (error) return <p role="alert">{error}</p>;
  const found = all?.filter(item => normalize(item.category + " " + item.filename).includes(term)) ?? [];
  return <section className="home-pane vault-sounds" aria-label="Gravações encontradas">
    <h3>{all ? `Gravações · ${found.length}` : "Procurando gravações…"}</h3>
    {found.slice(0, SHOWN).map(item => <ClipInfo key={item.clip_id} clipId={item.clip_id} title={item.category}>{item.filename}<small>{clock(item.duration_sec)}</small></ClipInfo>)}
    {found.length > SHOWN && <p>Mostrando {SHOWN}. Refine a busca para ver as outras.</p>}
  </section>;
}
