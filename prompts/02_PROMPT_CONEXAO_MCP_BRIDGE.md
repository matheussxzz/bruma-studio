# Como Conectar a IA ao Audion Studio AI (Antigravity & Claude Code)

Este guia acompanha os templates em `config/mcp_antigravity_template.json` e `config/mcp_claude_code_template.json`.

---

## Opção A — Conexão no Antigravity (Gemini 4 Hydrogen)

1. Quando o binário `audion-studio-mcp.exe` for compilado na **Fase 3** (`cargo build --release -p mcp-bridge`), ele ficará em:
   `C:\Users\MATHEUS\.gemini\antigravity\scratch\audion-studio-ai\target\release\audion-studio-mcp.exe`
2. O próprio aplicativo desktop gera automaticamente um arquivo de sessão isolada em `<projeto>.audionproj/.runtime/mcp_antigravity.json` baseado em `config/mcp_antigravity_template.json`, preenchendo:
   - `${AUDION_VAULT_CACHE}` → pasta do `catalog.sqlite`
   - `${AUDION_PROJECT_BUNDLE}` → pasta do `.audionproj` atual
   - `${AUDION_VFX_ROOTS}` → pastas de VFX autorizadas **somente para leitura**
3. Se quiser testar manualmente pelo painel MCP do Antigravity durante o desenvolvimento, aponte a configuração MCP para o `audion-studio-mcp.exe` usando `config/mcp_antigravity_template.json`.

---

## Opção B — Conexão no Claude Code (Opus)

No Windows, o seu `claude.exe` já foi detectado em `C:\Users\MATHEUS\.local\bin\claude.exe`.
O orquestrador do aplicativo (`sidecar_manager.rs`) inicia a sessão segura passando flags estritas para impedir execução de shell e edição arbitrária de arquivos:

```powershell
claude `
  --mcp-config "C:\...\MeuVideo.audionproj\.runtime\mcp_claude.json" `
  --strict-mcp-config `
  --output-format stream-json `
  --verbose `
  --allowedTools "mcp__audion-studio__*" `
  --disallowedTools "Bash,Write,Edit,MultiEdit,Glob,Grep,WebFetch,WebSearch"
```

---

## Prompt de Teste da Ponte MCP (Smoke Test na Fase 3)

Depois de compilar o servidor `audion-studio-mcp.exe`, rode este prompt no Antigravity ou Claude Code conectado ao MCP para validar segurança e funcionamento:

```text
Execute um teste de ponta a ponta da ponte `audion-studio-mcp`:
1. Chame `vfx_search_library` com query "chuva" (limit 5) e confirme que nenhum path real do Windows aparece na resposta (apenas `clip_id`).
2. Chame `vfx_get_clip_analysis` no primeiro `clip_id` retornado.
3. Chame `project_check_uniqueness` e depois `project_apply_edl_draft` com `mode: "dry_run"` usando uma EDL inválida (ex.: `gain_db: 25.0`) para confirmar que o Guardião rejeita por segurança.
4. Em seguida envie uma EDL válida mínima conforme `config/edl.schema.json` e confirme que `dry_run` aprova sem gravar em `Exports/`.
```
