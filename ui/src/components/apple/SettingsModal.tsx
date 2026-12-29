import {ProviderConnections} from '../../ProviderConnections'
import {useCreativeMode} from '../../Creative'
import {chooseAi} from '../../chooseAi'
import {Optics} from '../../Glass'
import {applyTheme} from "../../theme"
import { useEffect, useState } from "react";
import { open } from "@tauri-apps/plugin-dialog";
import { api, isTauri } from "../../ipc/api";
import { useStudio } from "../../stores/studioStore";
import { AppleSlider } from "./AppleSlider";
import { LibraryPanel } from "./LibraryPanel";
import { ApiKeysPanel } from "./ApiKeysPanel";

function fmtBytes(b: number): string {
  if (b >= 1e9) return `${(b / 1e9).toFixed(2)} GB`;
  if (b >= 1e6) return `${(b / 1e6).toFixed(1)} MB`;
  if (b >= 1e3) return `${Math.round(b / 1e3)} KB`;
  return `${b} B`;
}

export function SettingsModal() {
  const {
    settingsOpen,
    settingsFocus,
    setSettingsOpen,
    settings,
    aiStatus,
    cacheStats,
    audioDevices,
    updateSettings,
    loadAudioDevices,
    refreshCacheStats,
    clearCache,
    registerMcp,
    aiModels,
    loadAiModels,
    aiError,
  } = useStudio();

  const [page,choose]=useState<string>("appearance")
  const mode=useCreativeMode()
  const [issue,fail]=useState('')
  const [savingModel,saving]=useState(false)
  async function saveModel(role:string,value:string){
    saving(true);fail('')
    try{await chooseAi(role,value);notifySaved('Modelo salvo')}catch(e){fail(String(e))}finally{saving(false)}
  }
  const [mini,setMini]=useState(()=>localStorage.getItem('miniOutput24')||'')

  const pages=[["appearance","Aparência"],["audio","Saída de áudio"],["library","Acervo"],["folder","Exportação"],["cache","Armazenamento"],["models","Modelos de IA"],["keys","Chaves de API"],["mcp","MCP"]]
  useEffect(()=>{if(settingsOpen)choose(settingsFocus||"appearance")},[settingsOpen,settingsFocus])
  const [cacheDraftMb, setCacheDraftMb] = useState<number>(6144);
  const [clearing, setClearing] = useState(false);
  const [refreshingDevices, setRefreshingDevices] = useState(false);
  const [savingNotice, setSavingNotice] = useState<string | null>(null);

  useEffect(() => {
    if (!settingsOpen) return;
    setCacheDraftMb(settings?.cache_max_mb ?? 6144);
    loadAudioDevices().catch(() => {});
    loadAiModels().catch(() => {});
    refreshCacheStats().catch(() => {});
  }, [settingsOpen, settings?.cache_max_mb, loadAudioDevices, refreshCacheStats]);

  useEffect(() => {
    if (settingsOpen && settingsFocus) {
      document.getElementById("audion-settings-" + settingsFocus)?.scrollIntoView({ block: "start" });
    }
  }, [settingsOpen, settingsFocus]);

  const [latency,showLatency]=useState('')
  useEffect(()=>{
    if(!settingsOpen||page!=='audio'||!isTauri())return
    let active=true
    async function refresh(){
      try{
        const result=await api.nativePosition()
        if(!active)return
        const ms=(us:number)=> (us/1000).toLocaleString('pt-BR',{maximumFractionDigits:2})+' ms'
        showLatency(result.is_playing&&result.output_period_us?
        ['Bloco de saída '+ms(result.output_period_us),result.seek_callback_us?'Último salto até o callback '+ms(result.seek_callback_us):'', 'Amostras em falta '+(result.underrun_frames??0)].filter(Boolean).join(' · '):'')
      }catch{if(active)showLatency('')}
    }
    void refresh()
    const id=setInterval(refresh,500)
    return()=>{active=false;clearInterval(id)}
  },[settingsOpen,page])
  if (!settingsOpen) return null;

  const notifySaved = (msg: string) => {
    setSavingNotice(msg);
    window.setTimeout(() => setSavingNotice((cur) => (cur === msg ? null : cur)), 2200);
  };

  const pickExportsDir = async () => {
    if (!isTauri()) {
      notifySaved("Seletor nativo disponível apenas no aplicativo desktop.");
      return;
    }
    const dir = await open({ directory: true, multiple: false });
    if (typeof dir === "string") {
      await updateSettings({ exportsDir: dir });
      notifySaved("Pasta Exports atualizada.");
    }
  };

  const selectAudioDevice = async (deviceNameOrDefault: string | null) => {
    // Passa "" para limpar explicitamente no backend Rust (Some("") -> None)
    await updateSettings({ audioOutputDevice: deviceNameOrDefault ?? "" });
    notifySaved(
      deviceNameOrDefault
        ? `Saída selecionada: ${deviceNameOrDefault}`
        : "Saída restaurada para Padrão do Sistema"
    );
  };

  const handleRefreshDevices = async () => {
    setRefreshingDevices(true);
    try {
      await loadAudioDevices();
    } finally {
      setRefreshingDevices(false);
    }
  };

  const handleClearCache = async () => {
    setClearing(true);
    try {
      await clearCache();
      notifySaved("Cache de proxies limpo com sucesso.");
    } finally {
      setClearing(false);
    }
  };

  const usedPct =
    cacheStats && cacheStats.max_bytes > 0
      ? Math.min(100, Math.round((cacheStats.total_bytes / cacheStats.max_bytes) * 100))
      : 0;

  return (
    <div
      className="modal-backdrop settings-backdrop"
      onMouseDown={(e) => {
        if (e.target === e.currentTarget) setSettingsOpen(false);
      }}
    >
      <div className="modal-card settings-modal preferences" role="dialog" aria-modal="true" aria-label="Ajustes do Bruma Studio">
        <nav className="prefs-nav"><h2><img src="/bruma.png" width="32" alt=""/>Ajustes</h2>
          {pages.map(([id,label])=><button key={id} aria-pressed={id===page} onClick={()=>choose(id)}>{label}</button>)}
        </nav>
        <div className="prefs-main">
        <header><h2>{pages.find(p=>p[0]===page)?.[1]}</h2><small>{savingNotice}</small><button className="btn" onClick={()=>setSettingsOpen(false)}>Concluído</button></header>
        <div className="settings-sections" key={page} data-page={page}>
          {page==="appearance"&&<section className="looks"><h3>Tema do Bruma</h3><div>{[["system","Windows"],["light","Claro"],["dark","Escuro"]].map(([id,label])=><button key={id} className={id} aria-pressed={(localStorage.getItem("audion-rain-theme")||"system")===id} onClick={()=>{applyTheme(id);notifySaved("Tema · "+label)}}><i/><span>{label}</span></button>)}</div><p>Windows acompanha automaticamente o tema do sistema. As mudanças de aparência são salvas neste computador.</p><Optics/></section>}
          {page==="library"&&<div id="audion-settings-library"><LibraryPanel /></div>}
          {/* 1. Dispositivo de Saída de Áudio (Radio Cards sem <select>) */}
          <section hidden={page!=="audio"} className="vault-box">
            <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center", marginBottom: 8 }}>
              <div>
                <span className="field-label" style={{ marginBottom: 2 }}>
                  Dispositivo de Saída de Áudio (WASAPI)
                </span>
                <div style={{ fontSize: 11.5, color: "var(--text-secondary)" }}>
                  Aplica na próxima reprodução em tempo real
                </div>
              </div>
              <button
                type="button"
                className="btn"
                disabled={refreshingDevices}
                onClick={handleRefreshDevices}
              >
                {refreshingDevices ? "Atualizando..." : "Atualizar dispositivos"}
              </button>
            </div>

            <label style={{display:'flex',alignItems:'center',gap:12,padding:'12px 14px',marginBottom:12,borderRadius:14,background:'rgba(127,145,167,.13)'}}>
              <input type="checkbox" checked={!!settings?.exclusive_preview} onChange={e=>void updateSettings({exclusivePreview:e.currentTarget.checked})}/>
              <span><strong>Prévia exclusiva · WASAPI</strong><small style={{display:'block',lineHeight:1.45,marginTop:4}}>Usa a saída em PCM de 16 bits na taxa do dispositivo e pode interromper outros aplicativos. A exportação mantém a resolução escolhida. Se não houver som, desmarque e inicie a reprodução novamente.</small></span>
            </label>
            <p style={{fontSize:12,margin:'6px 0 12px',fontVariantNumeric:'tabular-nums',color:'var(--text-secondary)'}}>{latency||'Inicie a reprodução para conferir o bloco da saída ativa e as amostras em falta.'}</p>
            <label style={{display:'grid',gap:7,padding:'12px 14px',marginBottom:16,borderRadius:14,background:'rgba(127,145,167,.13)'}}>
              <strong>Saída do miniplayer</strong>
              <select aria-label="Saída do miniplayer" style={{width:'100%',minWidth:0}} value={mini} onChange={e=>{
                localStorage.setItem('miniOutput24',e.target.value)
                setMini(e.target.value)
              }}>
                <option value="">Usar a saída do editor</option>
                {mini&&!audioDevices.some(d=>d.name===mini)&&<option value={mini}>Indisponível · usando o padrão do Windows</option>}
                {[...audioDevices].sort((a,b)=>(a.shared_min_us??Infinity)-(b.shared_min_us??Infinity)).map(d=>
                  <option key={d.name} value={d.name}>{d.shared_min_us?(Math.max(/steelseries sonar/i.test(d.name)?3000:0,d.shared_min_us)/1000).toLocaleString('pt-BR')+' ms · ':''}{d.name} · {d.sample_rate/1000} kHz</option>)}
              </select>
              <small style={{lineHeight:1.45}}>Bloco compartilhado previsto. No Sonar, o Bruma pede pelo menos 3 ms para manter o ritmo da prévia. A escolha vale ao reabrir a prévia de um projeto. Para uma saída virtual, confira o destino dos fones no aplicativo de áudio.</small>
            </label>
            <div className="device-radio-list" role="radiogroup" aria-label="Dispositivo de Saída de Áudio">
              <button
                type="button"
                role="radio"
                aria-checked={!settings?.audio_output_device}
                className={`device-radio-card ${!settings?.audio_output_device ? "selected" : ""}`}
                onClick={() => selectAudioDevice(null)}
              >
                <span className="device-radio-dot" />
                <div style={{ flex: 1, textAlign: "left" }}>
                  <div style={{ fontWeight: 600, fontSize: 12.5 }}>Padrão do Sistema (Windows)</div>
                  <div style={{ fontSize: 11, color: "var(--text-secondary)" }}>
                    Segue automaticamente a saída ativa do Windows
                  </div>
                </div>
                <span className="badge mono" style={{ fontSize: 10 }}>AUTO</span>
              </button>

              {audioDevices.map((dev) => {
                const isSelected = settings?.audio_output_device === dev.name;
                return (
                  <button
                    key={dev.name}
                    type="button"
                    role="radio"
                    aria-checked={isSelected}
                    className={`device-radio-card ${isSelected ? "selected" : ""}`}
                    onClick={() => selectAudioDevice(dev.name)}
                  >
                    <span className="device-radio-dot" />
                    <div style={{ flex: 1, textAlign: "left", minWidth: 0 }}>
                      <div
                        style={{
                          fontWeight: 600,
                          fontSize: 12.5,
                          whiteSpace: "nowrap",
                          overflow: "hidden",
                          textOverflow: "ellipsis",
                        }}
                      >
                        {dev.name}
                      </div>
                      <div className="mono" style={{ fontSize: 10.5, color: "var(--text-secondary)" }}>
                        {(dev.sample_rate / 1000).toFixed(1)} kHz · {dev.channels} canais
                      </div>
                    </div>
                    {dev.is_default && (
                      <span className="badge" style={{ fontSize: 10, color: "#8ec8ff" }}>
                        Padrão OS
                      </span>
                    )}
                  </button>
                );
              })}
            </div>
          </section>

          {/* 2. Pasta de Exportação */}
          <section hidden={page!=="folder"} className="vault-box">
            <span className="field-label">Pasta de Exportação (Exports/)</span>
            <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", gap: 10, flexWrap: "wrap" }}>
              <div
                className="mono"
                style={{
                  flex: 1,
                  minWidth: 220,
                  fontSize: 11.5,
                  padding: "8px 10px",
                  borderRadius: 8,
                  background: "rgba(0,0,0,0.35)",
                  border: "1px solid var(--border-hairline)",
                  color: "var(--text-primary)",
                  overflow: "hidden",
                  textOverflow: "ellipsis",
                  whiteSpace: "nowrap",
                }}
                title={settings?.exports_dir}
              >
                {settings?.exports_dir ?? "—"}
              </div>
              <div style={{ display: "flex", gap: 6 }}>
                <button type="button" className="btn" onClick={pickExportsDir}>
                  Escolher Pasta...
                </button>
                {settings?.exports_dir && (
                  <button type="button" className="btn" onClick={() => api.openPath(settings.exports_dir)}>
                    Abrir Pasta
                  </button>
                )}
              </div>
            </div>
          </section>

          {/* 3. Cache SSD (Proxies Float32 + .peaks) */}
          <section hidden={page!=="cache"} className="vault-box">
            <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center", marginBottom: 8 }}>
              <div>
                <span className="field-label" style={{ marginBottom: 2 }}>
                  Cache SSD (Proxies Float32 &amp; Waveforms .peaks)
                </span>
                <div className="mono" style={{ fontSize: 11, color: "var(--text-secondary)" }}>
                  {cacheStats
                    ? `${fmtBytes(cacheStats.total_bytes)} em uso (${cacheStats.proxy_count} proxies = ${fmtBytes(
                        cacheStats.proxy_bytes
                      )} · peaks = ${fmtBytes(cacheStats.peaks_bytes)})`
                    : "Calculando tamanho do cache..."}
                </div>
              </div>
              <button
                type="button"
                className="btn"
                disabled={clearing || (cacheStats?.proxy_count ?? 0) === 0}
                onClick={handleClearCache}
              >
                {clearing ? "Limpando..." : "Limpar proxies"}
              </button>
            </div>

            <div className="progress-track" style={{ marginBottom: 12 }}>
              <div className="progress-fill" style={{ transform: `scaleX(${(usedPct) / 100})` }} />
            </div>

            <AppleSlider
              label="Limite Máximo do Cache LRU"
              min={1024}
              max={16384}
              step={512}
              defaultValue={6144}
              value={cacheDraftMb}
              formatValue={(mb) => `${(mb / 1024).toFixed(1)} GB (${Math.round(mb)} MB)`}
              onChange={(mb) => setCacheDraftMb(mb)}
              onCommit={async (mb) => {
                await updateSettings({ cacheMaxMb: mb });
                notifySaved(`Limite de cache ajustado para ${(mb / 1024).toFixed(1)} GB.`);
              }}
            />
          </section>

          {/* 4. Modelos de IA por agente + MCP */}
          <section hidden={page!=="models"} className="vault-box" id="audion-settings-models">
            {settingsOpen&&page==="models"&&<ProviderConnections navigate={choose}/>}
            {(issue||aiError)&&<p role="alert">{issue||aiError}</p>}
            {aiModels?.roles.map((r) => {
              const current = aiModels.models.find((m) => m.id === r.model);
              const image=r.role==='descritor_imagem'
              const local=image&&mode.vision
              const provider = local?'qwen':r.role==='diretor'&&mode.internal?'interno':current?.provider ?? r.provider ?? "claude";
              const selected=local?(mode.mode==='Automático'?'qwen-auto':'qwen-'+mode.model):provider==='interno'?'studio-builtin':r.model
              const providers = (aiModels.providers ?? []).filter((p) => !image || p.id !== "interno");
              const models = aiModels.models.filter(
                (m) =>
                  (m.provider ?? "claude") === provider &&
                  (r.role !== "descritor_imagem" || m.vision || m.runtime === "mcp_host"),
              );
              const provAvailable = providers.find((p) => p.id === provider)?.available ?? true;
              return (
                <div key={r.role} className="model-row model-row-v5">
                  <div>
                    <div className="team-name">{r.label}</div>
                    <div className="model-note">
                      {local?'Verifique o servidor Qwen acima.':provider==="mcp"?"Use o chat externo e importe o JSON.":!provAvailable?"Confira a instalação e as credenciais.":aiModels.models.find(m=>m.id===selected)?.note}
                    </div>
                  </div>
                  <div className="model-selects">
                    <select
                      className="model-select"
                      value={provider}
                      aria-label={`Provedor do agente ${r.label}`}
                      disabled={savingModel}
                      onChange={e=>{
                        const id=e.target.value
                        const next=id==='qwen'?'qwen-4B':id==='interno'?'studio-builtin':aiModels.models.find(m=>m.provider===id&&(!image||m.vision||m.runtime==='mcp_host'))?.id
                        if(next)void saveModel(r.role,next)
                        else fail('Nenhum modelo encontrado para esse provedor. Verifique o login e atualize a lista.')
                      }}>
                      {image&&<option value="qwen">Qwen local</option>}
                      {image&&<option value="interno">Análise básica local</option>}
                      {providers.map((p) => (
                        <option key={p.id} value={p.id}>
                          {p.label}
                          {p.available ? "" : " (não instalado)"}
                        </option>
                      ))}
                    </select>
                    <select
                      className="model-select"
                      value={selected}
                      aria-label={'Modelo do agente '+r.label}
                      disabled={savingModel}
                      onChange={e=>void saveModel(r.role,e.target.value)}>
                      {local&&<><option value="qwen-4B">Qwen3-VL 4B</option><option value="qwen-2B">Qwen3-VL 2B</option><option value="qwen-auto">Automático</option></>}
                      {image&&provider==='interno'&&<option value="studio-builtin">Cores e pistas do nome</option>}
                      {models.map((m) => (
                        <option key={m.id} value={m.id}>
                          {m.label}
                        </option>
                      ))}
                    </select>
                  </div>
                </div>
              );
            })}
          </section>

          {page==="keys"&&<ApiKeysPanel />}

          <section hidden={page!=="mcp"} className="vault-box" id="audion-settings-mcp">
            <div className="panel-head" style={{ marginBottom: 8 }}>
              <span className="panel-title">Ponte MCP</span>
              <button type="button" className="btn" onClick={() => { if (confirm("Configurar Bruma Studio no Antigravity, Claude Code e Codex disponíveis neste computador?")) void registerMcp() }}>
                Registrar nos aplicativos
              </button>
            </div>
            <div className="model-row">
              <span className="team-name">Antigravity</span>
              <span className="field-hint">
                <span className={`dot ${aiStatus?.antigravity_mcp_registered ? "green" : "amber"}`} />
                {aiStatus?.antigravity_mcp_registered ? "Registrado" : "Pendente"}
              </span>
            </div>
            <div className="model-row">
              <span className="team-name">Claude Code</span>
              <span className="field-hint">
                <span className={`dot ${aiStatus?.claude_code_mcp_registered ? "green" : "amber"}`} />
                {aiStatus?.claude_code_mcp_registered ? "Registrado" : "Pendente"}
              </span>
            </div>
            <div className="model-row">
              <span className="team-name">Codex</span>
              <span className="field-hint">
                <span className={`dot ${aiStatus?.codex_mcp_registered ? "green" : "amber"}`} />
                {aiStatus?.codex_mcp_registered ? "Registrado" : "Pendente"}
              </span>
            </div>
            <div className="model-note">Modo sandbox estrito: sem terminal, acervo somente leitura.</div>
            {aiStatus?.mcp_binary_path && (
              <div className="mono model-note">{aiStatus.mcp_binary_path}</div>
            )}
          </section>
        </div></div>
      </div>
    </div>
  );
}


