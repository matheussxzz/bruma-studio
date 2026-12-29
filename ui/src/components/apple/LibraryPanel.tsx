import { useEffect, useState } from "react";
import { open, save } from "@tauri-apps/plugin-dialog";
import { api, isTauri } from "../../ipc/api";
import type { LibraryProgress, LibraryStatus } from "../../ipc/types";
import { useStudio } from "../../stores/studioStore";

function gb(b: number): string {
  return `${(b / 1e9).toFixed(b >= 1e10 ? 0 : 1)} GB`;
}

const STAGE: Record<string, string> = {
  copying: "Copiando para este PC",
  packing: "Criando pacote",
  importing: "Importando pacote",
};

/**
 * v5.1: acervo local (cópia do Google Drive para o PC) e pacotes de atualização `.audionpack`.
 * O catálogo reconhece cada gravação pelo conteúdo, então mudar de pasta mantém o histórico.
 */
import { ScanStatus } from "../ScanStatus";

export function LibraryPanel() {
  const [status, setStatus] = useState<LibraryStatus | null>(null);
  const [progress, setProgress] = useState<LibraryProgress | null>(null);
  const [message, setMessage] = useState<{ ok: boolean; text: string } | null>(null);
  const [since, setSince] = useState("");
  const [busy, setBusy] = useState(false);

  const refresh = async () => {
    const st = await api.libraryStatus().catch(() => null);
    setStatus(st);
  };

  useEffect(() => {
    void refresh();
    const un1 = api.onLibraryProgress((p) => {
      setBusy(true);
      setProgress(p);
    });
    const un2 = api.onLibraryDone(async (d) => {
      setBusy(false);
      setProgress(null);
      setMessage({ ok: d.ok, text: d.message });
      await refresh();
      const categories = await api.getCategories().catch(() => null);
      const settings = await api.getSettings().catch(() => null);
      useStudio.setState({
        scanProgress: null,
        ...(categories ? { categories } : {}),
        ...(settings ? { settings } : {}),
      });
    });
    return () => {
      un1.then((f) => f());
      un2.then((f) => f());
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  const run = async (fn: () => Promise<void>) => {
    setMessage(null);
    try {
      setBusy(true);
      await fn();
    } catch (e) {
      setBusy(false);
      setMessage({ ok: false, text: String(e) });
    }
  };

  const copyTo = async (dest: string | null) => run(() => api.copyLibraryToLocal(dest));

  const pickOtherFolder = async () => {
    if (!isTauri()) return;
    const dir = await open({ directory: true, multiple: false });
    if (typeof dir === "string") await copyTo(dir);
  };

  const exportPack = async () => {
    if (!isTauri()) return;
    const stamp = since || new Date().toISOString().slice(0, 10);
    const out = await save({
      defaultPath: `acervo_${stamp}.audionpack`,
      filters: [{ name: "Pacote de áudios do Audion", extensions: ["audionpack"] }],
    });
    if (typeof out === "string") await run(() => api.exportLibraryPack(since || null, out));
  };

  const importPack = async () => {
    if (!isTauri()) return;
    const f = await open({
      multiple: false,
      filters: [{ name: "Pacote de áudios do Audion", extensions: ["audionpack"] }],
    });
    if (typeof f === "string") await run(() => api.importLibraryPack(f));
  };

  const pct = progress && progress.total_bytes > 0 ? Math.round((progress.done_bytes / progress.total_bytes) * 100) : 0;
  const onCloud = (status?.cloud_roots.length ?? 0) > 0;

  return (
    <section className="vault-box">
      <div className="panel-head" style={{ marginBottom: 8 }}>
        <span className="panel-title">Acervo de gravações</span>
        <span className="field-hint">Somente leitura</span>
      </div>

      {status?.roots.map((r) => (
        <div key={r} className="model-row">
          <span className="mono model-note" style={{ marginTop: 0, overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" }} title={r}>
            {r}
          </span>
          <span className="field-hint">{status.cloud_roots.includes(r) ? "Nuvem (mais lento)" : "Neste PC"}</span>
        </div>
      ))}

      {onCloud && (
        <div className="model-note" style={{ margin: "8px 0" }}>
          O acervo está numa pasta de nuvem: a análise e a exportação ficam lentas. Copiar para este PC mantém todo o histórico
          (originalidade e projetos), porque cada gravação é reconhecida pelo conteúdo.
        </div>
      )}

      {busy && progress && (
        <div className="scan-progress" style={{ margin: "8px 0" }}>
          <div className="progress-track">
            <div className="progress-fill" style={{ transform: `scaleX(${(pct) / 100})` }} />
          </div>
          <div className="field-hint mono">
            {STAGE[progress.stage] ?? progress.stage} · {progress.done_files}/{progress.total_files} · {gb(progress.done_bytes)} de{" "}
            {gb(progress.total_bytes)} · {pct}%
          </div>
          <div className="field-hint mono" style={{ overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" }}>
            {progress.current}
          </div>
        </div>
      )}

      <ScanStatus />

      {message && (
        <div className={message.ok ? "field-caption" : "field-warning"} style={{ marginBottom: 8 }}>
          {message.text}
        </div>
      )}

      <div className="btn-row" style={{ flexWrap: "wrap", marginTop: 8 }}>
        {busy ? (
          <button type="button" className="btn" onClick={() => api.cancelLibraryJob()}>
            Cancelar
          </button>
        ) : (
          <>
            <button
              type="button"
              className="btn"
              disabled={!status}
              onClick={() => copyTo(null)}
              title={status ? `Copia para ${status.local_default}` : undefined}
            >
              Copiar acervo para a pasta do programa
            </button>
            <button type="button" className="btn btn-quiet" onClick={pickOtherFolder}>
              Copiar para outra pasta…
            </button>
          </>
        )}
      </div>
      {status && !busy && (
        <div className="model-note">
          Pasta do programa: <span className="mono">{status.local_default}</span>. Uma pasta chamada <span className="mono">acervo</span> ao
          lado do programa entra sozinha no acervo. Se a cópia parar no meio, rodar de novo continua de onde parou.
        </div>
      )}

      <div className="panel-head" style={{ marginTop: 16, marginBottom: 8 }}>
        <span className="panel-title">Pacotes de atualização</span>
      </div>
      <div className="model-row">
        <div>
          <div className="team-name">Criar pacote</div>
          <div className="model-note">Junta num arquivo .audionpack as gravações indexadas a partir da data (vazio = todas).</div>
        </div>
        <div className="btn-row">
          <input
            type="date"
            className="model-select"
            value={since}
            onChange={(e) => setSince(e.target.value)}
            aria-label="Gravações indexadas a partir de"
          />
          <button type="button" className="btn" disabled={busy} onClick={exportPack}>
            Criar…
          </button>
        </div>
      </div>
      <div className="model-row">
        <div>
          <div className="team-name">Importar pacote</div>
          <div className="model-note">Copia as gravações novas para o acervo local e reindexa. Nada que já existe é sobrescrito.</div>
        </div>
        <button type="button" className="btn" disabled={busy} onClick={importPack}>
          Importar…
        </button>
      </div>
    </section>
  );
}
