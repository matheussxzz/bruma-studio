# Bruma Studio v2.8.0

## Diretor de som na v2.8.0

Para interromper a montagem, clique em **Cancelar** no Diretor de som. Aguarde a mensagem **Cancelando criação…** desaparecer. O Bruma volta a **Novo projeto** com a imagem, o título, a narrativa e os ajustes da mesma sessão. Você pode editar os campos e clicar em **Gerar áudio** novamente. A nova geração começa do início.

O cancelamento fica disponível até o início da gravação final da timeline e do histórico. Depois desse ponto, o Bruma conclui a gravação e abre o editor. A espera para parar depende da leitura de disco e da operação em andamento. As tentativas canceladas ficam fora de Projetos recentes. A preservação do formulário vale enquanto o app permanece aberto.

Ao cancelar, o Bruma espera o motor parar e apaga os arquivos de trabalho da tentativa, incluindo a cópia da capa, o registro de montagem e os novos arquivos de áudio e formas de onda ainda provisórios. A imagem original, as gravações e o cache anterior são preservados. Se houver conteúdo desconhecido na pasta do projeto, ela é preservada e aparece um aviso. A limpeza vale para cancelamentos nesta versão, sem varrer pastas de versões anteriores.

Ao escolher **Gerar áudio**, o Diretor de som mostra a operação em curso e o tempo decorrido. A barra conserva o maior percentual informado durante a composição. Ela pode permanecer parada enquanto o motor prepara gravações ou mede o volume. A etapa e o registro acompanham também novas tentativas.

Em **Ver progresso**, alterne entre **Etapas** e **Log**. Os indicadores mostram reuso de trechos, distância criativa e volume alvo conforme os dados chegam. O alvo em LUFS orienta a mixagem. O volume integrado do arquivo completo só é conhecido depois da exportação.

O editor abre automaticamente assim que o projeto tem timeline e relatório. Em caso de erro, consulte o registro e escolha **Voltar ao projeto**. Durante a composição, Escape e cliques fora do cartão não fecham a tela.

## Novo projeto e sensações

Escolha um perfil antes de analisar a imagem para orientar a narrativa. No computador, os seis presets ficam abaixo do compositor. Em janelas de até 820 px de largura, aparecem no topo. Use as setas para mudar de sensação. A descrição indica como o som evolui. O alvo base é a referência em intensidade equilibrada. O motor ajusta esse valor conforme a intensidade da cena.

Solte uma imagem e clique em **Analisar imagem** quando quiser. Também é possível escrever o título e a narrativa. Use **Prioridades** para escolher gravações ou pastas de preferência. A busca no acervo filtra somente a lista. Para gerar 15 minutos, indique 0 h e 15 min. O botão **Gerar áudio** permanece no rodapé.

## Escolher a saída do miniplayer

Abra Ajustes → Saída de áudio → Saída do miniplayer. A lista mostra primeiro as saídas com menor bloco compartilhado previsto. Para o SteelSeries Sonar, o miniplayer solicita pelo menos 3 ms para evitar que o relógio da prévia avance rápido demais. Esse tempo exclui a transmissão sem fio, o processamento de dispositivos virtuais e o tempo até os fones. A configuração inicial acompanha a saída do editor. Neste PC, use Sonar Gaming para a prévia rápida. Evite o Sonar Chat, que apresentou desvio de tempo mesmo com blocos de 3 ms.

Para testar outro dispositivo, escolha o nome e reabra a prévia de um projeto recente. Um dispositivo escolhido aqui usa WASAPI compartilhado, mesmo quando o editor usa saída exclusiva. Se estiver desconectado, o Bruma tenta a saída padrão do Windows. Se escolher o Sonar, confira o destino do áudio no SteelSeries GG. Para conferir a mixagem, prefira a saída direta dos fones. A opção não modifica a exportação, a reprodução de Ambiente ou o padrão do Windows.

## Retomada do miniplayer

Ao pausar um projeto recente, o Bruma conserva a sessão de áudio e a fila de amostras. Reproduzir retoma do ponto pausado. Fechar o miniplayer libera a saída. A transição dura cerca de 1 ms para suavizar o corte. A primeira abertura do projeto ainda exige preparar a mixagem.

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


A dependência local vendor/cpal preserva a licença de CPAL 0.15.3 e adapta a inicialização WASAPI para negociar o período compartilhado via IAudioClient3, com fallback para Initialize. Mantenha a pasta ao recompilar.

O fork local também inclui BufferSize::Exclusive em Windows. O fluxo usa um bloco completo por evento no modo exclusivo. A seleção é opcional e afeta apenas a prévia nativa.
