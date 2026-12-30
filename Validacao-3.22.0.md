# Validação da 3.22.0

Testes no Windows 11, com uma cópia dos dados do usuário. O perfil real não foi usado para exportar.

## O que mudou
- Diretor: campo "Áudio final e áudios usados". A pasta fica gravada no projeto e as variações a herdam.
- Exportação: cópia de cada gravação audível em `Áudios usados`, dentro da pasta do vídeo. Ligada quando o projeto tem pasta própria; nos demais, é opcional na janela de exportação.
- Se a cópia de uma gravação falhar, a exportação continua e avisa.
- Pasta dentro do acervo é recusada antes de criar o projeto.
- Botão da fila com o texto inteiro. A barra do editor não corta nem sobrepõe botões.

## Resultados
- Suíte completa: 200 testes do motor (2 desativados no código), 30 do aplicativo (9 desativados), 4 do MCP, 41 da interface e 30 casos do laboratório, sem falhas. Depois dela mudou uma linha de estilo da barra do editor, e os testes da interface foram repetidos.
- Pela janela do programa, antes desse último ajuste de estilo: projeto de 10 minutos criado no Diretor com pasta escolhida e exportado em WAV, MP3 e M4A. As 7 gravações copiadas são idênticas às do acervo (SHA-256). A variação herdou a pasta.
- Volume medido por ffmpeg: WAV -20,7, MP3 -20,7 e M4A -20,9 LUFS, para alvo de -20,6. Picos entre -1,4 e -1,9 dBTP.
- No executável final: pacote conferido e barra do editor medida de 1160 a 1920 px, com a fila vazia, "1 · 15%" e "12 · 100% · pausada".

## Não verificado
- O clique no seletor de pastas do Windows: o teste entregou a pasta direto ao campo.
- Escuta humana, exportações de várias horas, instalação por cima da versão atual e Linux.
