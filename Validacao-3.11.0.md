# Bruma Studio v3.11.0: modo agente e validação

## Validado
- Aplicativo: 23 testes sem falhas e 9 ignorados, na versão final. Motor (134), MCP (4) e interface (21) passaram antes dos últimos ajustes, que ficaram só no aplicativo.
- Fluxo real pelo LOFTPIX, com o Codex e um perfil de teste: foto de 29 MB, direção, título, narrativa, 5 camadas e MP3 de 30 minutos na pasta do vídeo.
- MP3 medido pelo FFmpeg: 1800,02 s, -19,9 LUFS (alvo -19,5), pico de -1,4 dBTP, sem silêncio.
- Retomada depois de reiniciar o LOFTPIX durante a exportação.

## Não verificado
- Audição humana.
- Áudio de 9 ou 10 horas pelo modo agente.
- Cena a partir de vídeo (MP4) em execução real.
- A regra "o tema da pasta entra no som" (última mudança) em execução real com a IA.
- Uma tentativa real de 10 minutos parou por reuso de gravações acima do limite. `variar` cobre esse caso, mas só foi testado com um Bruma simulado.
