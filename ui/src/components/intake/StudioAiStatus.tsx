import { useStudio } from "../../stores/studioStore";
import { Icon } from "../apple/Icon";

export function useStudioModel(role: string) {
  const models = useStudio(state => state.aiModels);
  const entry = models?.roles.find(item => item.role === role);
  const model = models?.models.find(item => item.id === entry?.model);
  const provider = models?.providers?.find(item => item.id === model?.provider);
  return { model, available: !!provider?.available, mcp: model?.runtime === "mcp_host" };
}

export function StudioAiStatus({ role = "diretor", compact = false }: { role?: string; compact?: boolean }) {
  const { model, available, mcp } = useStudioModel(role);
  const open = useStudio(state => state.setSettingsOpen);
  const status = useStudio(state => state.aiStatus);
  const registered = !!(status?.codex_mcp_registered || status?.claude_code_mcp_registered || status?.antigravity_mcp_registered);
  return <div className={"studio-ai-status" + (compact ? " compact" : "")}>
    <button type="button" className="status-pill" title={model ? model.label + " · Escolher modelo de IA" : "Escolher modelo de IA"} onClick={() => open(true, "models")}>
      <span className={"dot " + (available || mcp ? "green" : "amber")} />
      <span>{mcp ? "Só via MCP" : model?.label ?? "Modelos de IA"}</span>
    </button>
    {!compact && <>
      <button type="button" className="status-pill" onClick={() => open(true, "mcp")} title="Ponte MCP">
        <span className={"dot " + (registered ? "green" : "amber")} />{registered ? "MCP registrado" : "MCP pendente"}
      </button>
      <button type="button" className="btn btn-icon" title="Ajustes (Ctrl+,)" aria-label="Ajustes" onClick={() => open(true)}><Icon name="settings" size={15} /></button>
    </>}
  </div>;
}
