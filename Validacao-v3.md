# Validação • Bruma Studio 3.0.0
17 de dezembro de 2026. Windows, dados de teste separados da instalação ativa.

- 143 testes Rust padrão, 2 opcionais do motor (plano visual e exportação de sessão do Audition) e 17 testes Node aprovados. Sete testes com provedores externos não executados.
- Na cópia de 18 pastas da v2, a listagem reconheceu 16 projetos e manteve ocultas duas variações sem timeline. Foram copiados manifestos, dados de edição disponíveis, catálogo e configurações. Não foi feita uma restauração integral do computador.
- Executáveis e FFmpeg extraídos do instalador coincidiram com o ZIP. Ícone extraído e MCP 3.0.0 conferidos. Não foi feita instalação sobre a v2.
- Na versão extraída, a criação pela interface levou 74,563 s até a timeline de 36.000 segundos com sete faixas. A associação de canal e a abertura do relatório foram verificadas.
- Exportação de um trecho de 60 segundos em WAV e MP3 pelo Encoder em 8,4 s no pacote final. O Studio respondeu durante a tarefa. Uma entrada por mixagem no canal de envio. Na primeira execução, FFprobe confirmou WAV PCM 24 bits e MP3 320 kbps, ambos estéreo a 48 kHz. Não houve renderização integral de dez horas.
- Visão local testada durante o desenvolvimento com Qwen3-VL 4B Instruct. A cabana recebeu sugestões de calha e janela. Não foram enviados dados de projetos aos provedores externos.
- Cadastro de canal e publicação manual, criação de backup, verificação de senha, integridade, restauração de teste, reconhecimento de trechos repetidos e proteção exercitados. Não houve sincronização real com Google Drive.
