import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { isTauri } from "../../ipc/api";
import { useStudio } from "../../stores/studioStore";

type Status = { claude: boolean; codex: boolean; gemini: boolean };
type Prov = keyof Status;

const ROWS: { id: Prov; name: string; where: string; note: string; prefix: string }[] = [
  {
    id: "claude",
    name: "Claude Code",
    where: "console.anthropic.com → API Keys",
    note: "Opcional. Sem chave, usa o login da sua assinatura no Claude Code. Com chave, cobra por uso no Console.",
    prefix: "sk-ant-",
  },
  {
    id: "codex",
    name: "Codex",
    where: "platform.openai.com → API keys",
    note: "Opcional. Sem chave, usa o login do ChatGPT. Com chave, só as chamadas do app passam a cobrar na API.",
    prefix: "sk-",
  },
  {
    id: "gemini",
    name: "Gemini",
    where: "aistudio.google.com → Get API key",
    note: "Necessária para usar Gemini de dentro do app. O Antigravity continua só pelo MCP, sem reaproveitar o login dele.",
    prefix: "AIza",
  },
];

/** v5.2: chaves de API guardadas no Gerenciador de Credenciais do Windows (a tela nunca lê a chave). */
export function ApiKeysPanel() {
  const loadAiModels = useStudio((s) => s.loadAiModels);
  const [status, setStatus] = useState<Status | null>(null);
  const [draft, setDraft] = useState<Partial<Record<Prov, string>>>({});
  const [msg, setMsg] = useState<string | null>(null);

  useEffect(() => {
    if (!isTauri()) {
      setStatus({ claude: false, codex: false, gemini: false });
      return;
    }
    invoke<Status>("api_keys_status").then(setStatus).catch(() => {});
  }, []);

  const save = async (id: Prov) => {
    const key = (draft[id] ?? "").trim();
    if (!key) return;
    try {
      const st = await invoke<Status>("set_api_key", { provider: id, key });
      setStatus(st);
      setDraft((d) => ({ ...d, [id]: "" }));
      setMsg("Chave salva no cofre do Windows.");
      await loadAiModels();
    } catch (e) {
      setMsg(String(e));
    }
  };

  const remove = async (id: Prov) => {
    try {
      const st = await invoke<Status>("remove_api_key", { provider: id });
      setStatus(st);
      setMsg("Chave removida.");
      await loadAiModels();
    } catch (e) {
      setMsg(String(e));
    }
  };

  return (
    <section className="vault-box">
      <div className="panel-head" style={{ marginBottom: 8 }}>
        <span className="panel-title">Chaves de API</span>
        <span className="field-hint">Guardadas no Gerenciador de Credenciais do Windows</span>
      </div>
      {ROWS.map((r) => {
        const has = status?.[r.id] ?? false;
        return (
          <div key={r.id} className="model-row model-row-v5">
            <div>
              <div className="team-name">
                {r.name} <span className="field-hint">· {has ? "chave configurada" : "sem chave"}</span>
              </div>
              <div className="model-note">{r.note}</div>
              <div className="model-note mono">{r.where}</div>
            </div>
            <div className="btn-row">
              {has ? (
                <button type="button" className="btn" onClick={() => remove(r.id)}>
                  Remover chave
                </button>
              ) : (
                <>
                  <input
                    type="password"
                    className="model-select"
                    placeholder={`${r.prefix}…`}
                    value={draft[r.id] ?? ""}
                    autoComplete="off"
                    onChange={(e) => setDraft((d) => ({ ...d, [r.id]: e.target.value }))}
                    aria-label={`Chave de API do ${r.name}`}
                  />
                  <button type="button" className="btn" disabled={!(draft[r.id] ?? "").trim()} onClick={() => save(r.id)}>
                    Salvar
                  </button>
                </>
              )}
            </div>
          </div>
        );
      })}
      {msg && <div className="field-caption">{msg}</div>}
    </section>
  );
}
