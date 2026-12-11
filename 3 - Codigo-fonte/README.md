# Bruma Studio v1.2.0

Aplicativo para Windows x64 em Tauri 2, Rust e React. Derivado da cópia autorizada de Pluvora Audion 7.3.4. Este é o ponto inicial do versionamento Bruma. Os identificadores internos de alguns crates, comandos e do formato .audionproj foram mantidos para compatibilidade. O pacote web do Ambient Town foi excluído.

## Compilar

Use PowerShell 7, Node com npm, Rust estável MSVC, Visual Studio Build Tools para C++, WebView2 e NSIS 3. O script procura makensis na instalação local do Tauri ou no PATH. O parâmetro Ffmpeg aponta para a pasta da distribuição Windows com bin/ffmpeg.exe, README.txt e LICENSE.

```powershell
./Build.ps1 -Ffmpeg C:\ffmpeg
cargo test --release --workspace --no-fail-fast
```

Execute na raiz desta pasta. O script instala as dependências pelo lockfile, compila a interface e os binários, copia os arquivos para a pasta portátil ao lado desta pasta e gera instalador, ZIP e SHA256.txt. O ZIP usa uma lista explícita de arquivos. Não adicione dados pessoais à pasta ffmpeg. Para testar as credenciais, use uma sessão interativa de Windows. O teste cria e apaga uma credencial fictícia.

## Arquitetura

- ui/src/App.tsx gerencia transporte nativo, eventos e janelas. Start.tsx traz biblioteca, cenas, criação e projetos. Desk.tsx conecta a timeline de canvas, as ferramentas de tratamento e o painel de edição. bruma.css e desk.css acompanham o tema do sistema.
- ui/src/components/timeline usa TimelineStage e clipEdits. As formas de onda e o mapa de navegação compartilham a seleção com o painel RightDock. ui/src/stores/studioStore.ts persiste versões e coordena o áudio. Há componentes legados de referência fora do fluxo de produção em ambient, home e intake. Não reative a antiga ponte web sem revisar suas dependências.
- src-tauri/src/main.rs conecta a interface ao motor e aos provedores opcionais. A janela usa com.bruma.studio.v1. O nome do serviço de credenciais é bruma-studio-v1.
- engine/src mantém análise e catálogo SQLite, seleção por perfil, histórico, remix com semente, processamento por blocos, reprodução e exportação. render.rs produz WAV RF64, integra o FFmpeg e escreve capítulos. sesx.rs produz a sessão do Audition.
- mcp-bridge/src/main.rs implementa JSON-RPC em stdio. Os binários internos audion-studio-ai, audion-studio-mcp e audion-rain são empacotados como Bruma Studio, Bruma-MCP e Bruma-Chuva.
- installer.nsi é a receita de instalação usada por Build.ps1. Os arquivos antigos em scripts e src-tauri/windows não fazem parte da distribuição.

## Atualizar

Crie uma cópia da versão antes de alterar. Atualize Cargo.toml, src-tauri/tauri.conf.json e ui/package.json juntos, atualize os lockfiles e o Leia-me. Preserve Dados-v1 e a identidade do app nas atualizações compatíveis. Teste migrações com BRUMA_DATA_DIR apontando para uma cópia. Não registre um MCP de teste por cima do MCP em uso. Confira as versões no EXE e no handshake, valide os arquivos do ZIP e repita os testes de edição e exportação.

