# Prompt Mestre de Criação — **Audion Studio AI v1.0.0**

> **Como usar:** Defina a pasta `C:\Users\MATHEUS\.gemini\antigravity\scratch\audion-studio-ai\` como seu **Workspace Ativo** no Antigravity (ou abra nela o Claude Code) e cole este prompt para construir a **Versão 1.0.0** por fases controladas, usando todas as skills já instaladas e a arquitetura validada em `docs/`.

---

```text
Você vai construir a primeira versão funcional (v1.0.0) do aplicativo desktop pessoal para Windows chamado **Audion Studio AI** dentro deste workspace (`audion-studio-ai/`).

ANTES DE ESCREVER QUALQUER CÓDIGO:
1. Leia integralmente os documentos de arquitetura e contratos em:
   - `docs/00_ARQUITETURA_GERAL.md`
   - `docs/01_IA_PONTES_E_AGENTES.md`
   - `docs/02_MOTOR_AUDIO_10H_E_REMIX.md`
   - `docs/03_UI_UX_APPLE_STUDIO_PRO.md`
   - `docs/04_PASSO_A_PASSO_CRIACAO_V1.md`
   - `config/edl.schema.json`
   - `prompts/01_SISTEMA_EQUIPE_SOUND_DESIGN.md`
2. Ative e aplique as skills instaladas para cada camada (`tauri-v2`, `rust-best-practices`, `rust-async-patterns`, `vercel-react-best-practices`, `SQLite Database Expert`, `rust-mcp-server-generator`, `build-mcp-server`, `frontend-design`, `apple-design`, `multi-agent-review`, `audio-design`, `ffmpeg`).
3. Execute primeiro `scripts/security_autocheck.ps1` para validar o ambiente Windows (Rust, Node, FFmpeg, Claude CLI, skills e isolamento de pastas) e me informe se faltar alguma dependência de compilação antes de compilar.

REGRAS ARQUITETURAIS INVIOLÁVEIS:
- **Segurança em 3 Zonas:**
  - Zona A (Cofre VFX do usuário): SOMENTE LEITURA (`O_RDONLY` / `FILE_SHARE_READ`). A IA nunca recebe paths reais, apenas `clip_id` (`clip_<16hex>` do `blake3_hash`).
  - Zona B (`projects/<slug>.audionproj/`): `manifest.json`, `edl.json` (validada pelo `config/edl.schema.json`), `edl.history/`, `report.md`, `diagnostics/`.
  - Zona C (`Exports/`): escrita exclusiva do Motor DSP para WAV RF64 e MP3 320 kbps CBR. Zero acesso da IA.
- **Zero-Shell:** O servidor MCP `audion-studio-mcp` expõe exclusivamente as 7 ferramentas declarativas especificadas (`vfx_search_library`, `vfx_get_clip_analysis`, `project_check_uniqueness`, `project_apply_edl_draft`, `audio_render_diagnostic_sample`, `report_publish_edit_summary`, `studio_emit_agent_thought`). Jamais usar `cmd.exe /c` ou `powershell` dentro do código do app.
- **Orçamento de RAM (< 300 MB) para 10 horas:** Streaming chunked em `f64` (`4096` frames no preview real-time WASAPI; `65536` frames no render offline), cache `.peaks` multi-LOD, WAV RF64 obrigatório (> 4 GB) + TPDF Dithering + True-Peak Limiter `-1.0 dBTP` + pipe PCM para FFmpeg/LAME `320 kbps CBR` (`-1.2 dBTP` margem inter-codec) + tags ID3v2 com capa.
- **Visual Apple Studio Pro + Audition:** Seguir exatamente o design system em `docs/03_UI_UX_APPLE_STUDIO_PRO.md` e os mockups de referência em `docs/templates/`.

ESTRUTURA DE ENTREGA POR FASES (Pare e peça validação entre fases críticas):
- **Fase 1:** Workspace Cargo + Crate `engine` (Indexador paralelo `walkdir`/`rayon`/`blake3`, `catalog.sqlite` + FTS5 + `Project Uniqueness Registry`, gerador `.peaks` Multi-LOD, validador `AudionStudioEDL` v1.0.0) + testes unitários.
- **Fase 2:** Motor de Remixagem (`slicer.rs`, `markov_graph.rs`, `zero_cross.rs`, `crossfade.rs` equal-power, `uniqueness.rs`), Pipeline Anti-Chiado 5 estágios (`anti_hiss.rs`, `dynamics.rs`, `biquad.rs`), `RealtimeMixer` (`cpal`/WASAPI + `ringbuf` lock-free `< 50 ms`) e `OfflinePipeline` Dual-Sink (`wav_rf64_writer.rs` + `mp3_encoder.rs`).
- **Fase 3:** Crate `mcp-bridge` (`audion-studio-mcp` binário stdio/HTTP com as 7 ferramentas tipadas + bloqueio de path traversal) + adaptadores de sessão para Antigravity e Claude Code (`config/mcp_*.json`).
- **Fase 4:** Frontend `ui/` (Tauri 2 + React 19 + TypeScript + Canvas virtualizado 60-120 fps): Tela 1 (Estúdio de Criação Imagem+Título), Tela 2 (Timeline 10h + Curvas + Chat Equipe IA + Relatório + Inspetor), Tela 3 (Highlight Audition + Exportação WAV RF64 + 320 kbps).
- **Fase 5:** Equipe Multiagente interna (`prompts/01_SISTEMA_EQUIPE_SOUND_DESIGN.md`) integrada ao chat streaming e QA automático de ponta a ponta (teste sintético de 10h validando RAM < 300 MB, ausência de cliques/chiado e integridade RF64 + MP3 320 kbps).

Comece executando o diagnóstico de ambiente (`scripts/security_autocheck.ps1`) e apresentando o plano exato da Fase 1.
```
