import { useEffect, useState } from "react";
import { Fold } from "../../liquid/Primitives";
import { api } from "../../ipc/api";
import { usePreviewSound } from "../../ipc/usePreviewSound";
import { plural } from "../../text";
import type { Priorities } from "./rainScoreModel";

type Recording = Awaited<ReturnType<typeof api.listLibrary>>[number];
const SHOWN = 80;
const plain = (text: string) => text.normalize("NFD").replace(/[̀-ͯ]/g, "").toLowerCase();
const clock = (seconds: number) => seconds >= 90 ? Math.round(seconds / 60) + " min" : Math.round(seconds) + " s";

/** Os áudios do projeto: com algum marcado, o áudio inteiro usa só eles. */
export function ProjectSounds({ value, disabled, onChange }: {
  value: Priorities; disabled?: boolean; onChange: (next: Priorities) => void;
}) {
  const [open, setOpen] = useState(false);
  const [all, setAll] = useState<Recording[]>();
  const [query, setQuery] = useState("");
  const [folder, setFolder] = useState("");
  const [onlyChosen, setOnlyChosen] = useState(false);
  const [error, setError] = useState("");
  const { playing, toggle, stop } = usePreviewSound(setError);
  const chosen = new Set(value.only ?? []);

  useEffect(() => {
    if (!open) return;
    let stale = false;
    api.listLibrary().then(list => { if (!stale) setAll(list.sort((a, b) => a.file.localeCompare(b.file, "pt-BR"))); },
      cause => { if (!stale) setError(String(cause)); });
    return () => { stale = true; };
  }, [open]);

  const save = (next: Set<string>) => {
    if (!next.size) setOnlyChosen(false);
    onChange({ ...value, only: [...next] });
  };
  const mark = (items: string[], on: boolean) => {
    const next = new Set(chosen);
    for (const item of items) if (on) next.add(item); else next.delete(item);
    save(next);
  };
  const folders = new Map<string, number>();
  for (const { category } of all ?? []) folders.set(category, (folders.get(category) ?? 0) + 1);
  const words = plain(query).split(/\s+/).filter(Boolean);
  const found = (all ?? []).filter(item => (!folder || item.category === folder) && (!onlyChosen || chosen.has(item.file)) && words.every(word => plain(item.file).includes(word)));
  const known = new Set(all?.map(item => item.file));
  const missing = all ? [...chosen].filter(file => !known.has(file)) : [];
  const minutes = (all ?? []).reduce((total, item) => total + (chosen.has(item.file) ? item.duration_sec : 0), 0);
  const free = found.filter(item => !chosen.has(item.file)).map(item => item.file);

  return <div className="rain-priorities project-sounds"><Fold label={<>Áudios do projeto{chosen.size ? ` · ${chosen.size}` : " · acervo inteiro"}</>} onOpen={now => { setOpen(now); if (!now) stop(); }}>
    <p className="rain-priorities-hint">{chosen.size
      ? "O áudio inteiro usa só os marcados, e a narrativa parte deles. Com poucos, os sons se repetem mais."
      : "Marque os áudios que o projeto deve usar do começo ao fim. Sem nenhum marcado, o Bruma escolhe no acervo inteiro."}</p>
    <fieldset disabled={disabled} aria-label="Escolher áudios do projeto">
      <div className="rain-priority-add">
        <input type="search" value={query} placeholder="Buscar pelo nome ou pasta" aria-label="Buscar áudio para o projeto" onChange={event => setQuery(event.target.value)} />
        <select aria-label="Pasta do acervo" value={folder} onChange={event => setFolder(event.target.value)}>
          <option value="">Todas as pastas</option>
          {[...folders].map(([name, total]) => <option key={name} value={name}>{name} ({total})</option>)}
        </select>
      </div>
      <div className="project-sounds-actions">
        <button type="button" disabled={!found.length} onClick={() => mark(free.length ? free : found.map(item => item.file), !!free.length)}>
          {free.length || !found.length ? `Marcar ${free.length} da lista` : `Desmarcar ${found.length} da lista`}</button>
        <button type="button" aria-pressed={onlyChosen} disabled={!chosen.size} onClick={() => setOnlyChosen(!onlyChosen)}>Ver só os marcados</button>
        <button type="button" disabled={!chosen.size} onClick={() => save(new Set())}>Limpar</button>
        {chosen.size > 0 && all && <small role="status">{plural(chosen.size, "áudio", "áudios")} · {clock(minutes)} de gravação</small>}
      </div>
      {error && <p role="alert">{error}</p>}
      {missing.length > 0 && <ul className="sound-list">{missing.map(file => <li key={file}><span /><span>{file.split("/").at(-1)}<small>Não está mais no acervo</small></span>
        <button type="button" onClick={() => mark([file], false)}>Tirar</button></li>)}</ul>}
      {!all ? !error && <p className="rain-priorities-hint" role="status">Lendo o acervo…</p> : !found.length ? <p className="rain-priorities-hint" role="status">Nenhuma gravação encontrada.</p>
        : <ul className="sound-list">{found.slice(0, SHOWN).map(item => <li key={item.clip_id}>
          <button type="button" className="sound-play" aria-label={(playing === item.clip_id ? "Parar " : "Ouvir ") + item.filename} onClick={() => void toggle(item.clip_id)}>{playing === item.clip_id ? "■" : "▶"}</button>
          <label htmlFor={"som-" + item.clip_id} title={item.file}><span>{item.filename}<small>{item.category} · {clock(item.duration_sec)}</small></span></label>
          <input type="checkbox" id={"som-" + item.clip_id} checked={chosen.has(item.file)} onChange={event => mark([item.file], event.target.checked)} />
        </li>)}</ul>}
      {found.length > SHOWN && <p className="rain-priorities-hint">Mostrando {SHOWN} de {found.length}. Busque ou escolha uma pasta para ver os outros.</p>}
    </fieldset>
  </Fold></div>;
}
