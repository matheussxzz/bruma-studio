import { useEffect, useState } from "react";
import { api } from "../../ipc/api";
import type { SurfaceRecording } from "../../ipc/types";
import { ClipInfo } from "../ClipBadge";
import { usePreviewSound } from "../../ipc/usePreviewSound";
import { SURFACES } from "./surfaces";

/** Onde a chuva bate: a base do áudio, escolhida antes de criar. */
export function SurfacePicker({ value, file, disabled, onChange, onFile }: {
  value?: string; file?: string; disabled?: boolean;
  /** Trocar de superfície também solta a gravação fixada. */
  onChange: (surface?: string) => void; onFile: (file?: string) => void;
}) {
  const [list, setList] = useState<SurfaceRecording[]>();
  const [open, setOpen] = useState(false);
  const [error, setError] = useState("");
  const { playing, toggle, stop } = usePreviewSound(setError);
  useEffect(() => { setList(undefined); setError(""); stop(); }, [value, stop]);
  useEffect(() => {
    if (!open || !value || list) return;
    let stale = false;
    api.surfaceRecordings(value).then(found => { if (!stale) setList(found); }).catch(cause => { if (!stale) { setList([]); setError(String(cause)); } });
    return () => { stale = true; };
  }, [open, value, list]);

  return <fieldset className="surface-picker" disabled={disabled}>
    <legend>Base da chuva</legend>
    <div className="surface-options">
      {[["", "Automática"], ...SURFACES].map(([id, label]) =>
        <button key={id} type="button" aria-pressed={(value ?? "") === id} onClick={() => { if ((value ?? "") !== id) onChange(id || undefined); }}>{label}</button>)}
    </div>
    {!value ? <small>Automática segue a superfície que o título e a narrativa citam.</small> : <>
      <div className="surface-file">
        <span>{file ? file.split("/").at(-1) : "O motor escolhe a gravação menos usada"}</span>
        {file && <button type="button" onClick={() => onFile(undefined)}>Deixar o motor escolher</button>}
        <button type="button" aria-expanded={open} onClick={() => { setOpen(!open); stop(); }}>{open ? "Fechar lista" : "Ouvir e escolher"}</button>
      </div>
      {open && (!list ? <small role="status">Procurando no acervo…</small> : !list.length ? !error && <small role="status">O acervo não tem gravação para esta base.</small>
        : <ul className="sound-list">{list.map(item => <li key={item.clip_id}>
          <button type="button" className="sound-play" aria-label={(playing === item.clip_id ? "Parar " : "Ouvir ") + item.filename} onClick={() => void toggle(item.clip_id)}>{playing === item.clip_id ? "■" : "▶"}</button>
          <ClipInfo clipId={item.clip_id} title={item.file}>{item.filename}<small>{item.duration_sec >= 60 ? Math.round(item.duration_sec / 60) + " min" : Math.round(item.duration_sec) + " s"} · {item.used_in ? "usada em " + item.used_in + (item.used_in > 1 ? " vídeos" : " vídeo") : "ainda não usada"}</small></ClipInfo>
          <button type="button" aria-pressed={file === item.file} onClick={() => onFile(item.file)}>{file === item.file ? "Escolhida" : "Usar"}</button>
        </li>)}</ul>)}
      {file && <small>Esta gravação toca sozinha como base. Sem escolha, o motor alterna mais de uma.</small>}
    </>}
    {error && <small role="alert">{error}</small>}
  </fieldset>;
}
