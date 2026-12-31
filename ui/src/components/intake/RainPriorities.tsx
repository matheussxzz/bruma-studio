import {Fold} from '../../liquid/Primitives'
import { useMemo, useState } from "react";
import type { LibraryFile } from "./rainAgentTools";
import type { PinRole, Priorities } from "./rainScoreModel";

const ROLES: { id: PinRole; label: string }[] = [
  { id: "auto", label: "IA decide onde" },
  { id: "base", label: "Superfície (base)" },
  { id: "cama", label: "Camada contínua" },
  { id: "evento", label: "Evento pontual" },
];
const MAX_PINS = 12;

function plain(text: string) {
  return text.normalize("NFD").replace(/[̀-ͯ]/g, "").toLowerCase();
}

function fileName(path: string) {
  return path.split(/[\\/]/).at(-1) ?? path;
}

/**
 * Prioridades opcionais do projeto: sons obrigatórios (sempre entram, na camada escolhida)
 * e pastas preferidas (procuradas primeiro, sem limitar o acervo). Vazias por padrão.
 */
export function RainPriorities({ files, value, onChange, disabled, stale }: {
  files: LibraryFile[]; value: Priorities; onChange: (next: Priorities) => void; disabled?: boolean;
  /** As prioridades mudaram depois da última análise da imagem. */
  stale?: boolean;
}) {
  const [query, setQuery] = useState("");
  const [role, setRole] = useState<PinRole>("auto");
  const folders = useMemo(() => {
    const counts = new Map<string, number>();
    for (const { category } of files) counts.set(category, (counts.get(category) ?? 0) + 1);
    return [...counts].sort((a, b) => a[0].localeCompare(b[0], "pt-BR"));
  }, [files]);
  const pinnedFiles = new Set(value.pinned.map(pin => pin.file));
  const words = plain(query).split(/\s+/).filter(Boolean);
  const matches = words.length && query.trim().length >= 2
    ? files.filter(item => !pinnedFiles.has(item.file) && words.every(word => plain(item.file).includes(word))).slice(0, 8)
    : [];
  // Com áudios escolhidos para o projeto, preferir pastas não muda nada.
  const chosen = !!value.only?.length;
  const count = (chosen ? 0 : value.folders.length) + value.pinned.length;

  function pin(file: string) {
    if (value.pinned.length >= MAX_PINS) return;
    // Só uma superfície principal: a nova substitui a anterior.
    const pinned = value.pinned.filter(item => role !== "base" || item.role !== "base");
    onChange({ ...value, pinned: [...pinned, { file, role }] });
    setQuery("");
  }

  function toggleFolder(folder: string) {
    const folders = value.folders.includes(folder) ? value.folders.filter(item => item !== folder) : [...value.folders, folder];
    onChange({ ...value, folders });
  }

  return <div className="rain-priorities"><Fold label={<>Prioridades (opcional){count ? ` · ${count}` : ""}</>}>
    <p className="rain-priorities-hint">{chosen ? "Só entram os áudios do projeto. Aqui você diz onde um deles toca." : "Valem só neste projeto. Sem nada marcado, a IA escolhe livremente no acervo inteiro."}</p>
    {stale && <p className="rain-priorities-hint" role="status">Mudou depois da análise: o áudio já respeita as prioridades, mas reanalise a imagem para a narrativa ser montada em volta delas.</p>}

    <fieldset disabled={disabled}>
      <legend>Sons obrigatórios</legend>
      {value.pinned.length > 0 && <ul className="rain-priority-list">
        {value.pinned.map(item => <li key={item.file}>
          <span title={item.file}>{fileName(item.file)}</span>
          <select aria-label={"Camada de " + fileName(item.file)} value={item.role} onChange={event => {
            const next = event.target.value as PinRole;
            onChange({ ...value, pinned: value.pinned.map(other => other.file === item.file ? { ...other, role: next }
              : next === "base" && other.role === "base" ? { ...other, role: "auto" } : other) });
          }}>
            {ROLES.map(option => <option key={option.id} value={option.id}>{option.label}</option>)}
          </select>
          <button type="button" aria-label={"Remover " + fileName(item.file)} onClick={() => onChange({ ...value, pinned: value.pinned.filter(other => other.file !== item.file) })}>×</button>
        </li>)}
      </ul>}
      {value.pinned.length < MAX_PINS && <>
        <div className="rain-priority-add">
          <input value={query} placeholder="Buscar som pelo nome ou pasta" aria-label="Buscar som obrigatório" onChange={event => setQuery(event.target.value)} />
          <select aria-label="Camada do som" value={role} onChange={event => setRole(event.target.value as PinRole)}>
            {ROLES.map(option => <option key={option.id} value={option.id}>{option.label}</option>)}
          </select>
        </div>
        {matches.length > 0 && <ul className="rain-priority-matches">
          {matches.map(item => <li key={item.file}><button type="button" title={item.file} onClick={() => pin(item.file)}>
            <span>{fileName(item.file)}</span><small>{item.category}</small>
          </button></li>)}
        </ul>}
        {words.length > 0 && query.trim().length >= 2 && !matches.length && <p className="rain-priorities-hint">Nenhuma gravação com esse nome.</p>}
      </>}
    </fieldset>

    {!chosen && <fieldset disabled={disabled}>
      <legend>Pastas preferidas</legend>
      <div className="rain-priority-folders">
        {folders.map(([folder, total]) => <label key={folder}>
          <input type="checkbox" checked={value.folders.includes(folder)} onChange={() => toggleFolder(folder)} />
          {folder} <small>{total}</small>
        </label>)}
      </div>
    </fieldset>}
    {count > 0 && <button type="button" className="rain-priority-clear" disabled={disabled} onClick={() => onChange({ ...value, folders: [], pinned: [] })}>Limpar prioridades</button>}
  </Fold></div>;
}
