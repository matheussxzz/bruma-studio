# Validação da 3.23.0

Testes no Windows 11, com uma cópia dos dados do usuário. Projetos reais foram só lidos.

## O que mudou
- Arquivo > Sessão leve do Audition: `.sesx` com cada corte e emenda editável e cada gravação copiada uma vez em `Audio`.
- O modo anterior passou a se chamar "Sessão do Audition"; o que ele grava não mudou.

## Resultados
- Suíte completa: 200 testes do motor (2 desativados no código), 30 do aplicativo (9 desativados), 4 do MCP, 41 da interface e 30 casos do laboratório, sem falhas. Depois dela mudaram só um texto do menu e os documentos, e os testes da interface foram repetidos.
- Sessão leve gerada pela janela do programa final: projeto de 10 minutos em 5 s, com as 7 gravações.
- Sessão leve de um projeto de 10 horas: 18 s, 705 MB, 30.849 clipes.
- Adobe Audition 2027: abriu a sessão leve de 10 minutos (481 clipes, emendas no lugar) e a do modo fiel de 1 minuto, sem áudio faltando. A leve foi tocada por alguns segundos, com sinal nos medidores.
- Som comparado por cálculo, 1 minuto, sem efeitos nem desafinação nos dois modos: volume típico de cada camada a até 0,22 dB. Maior diferença num trecho de 2 s: 17 dB.
- Um WAV do acervo com 42 MB de zeros depois do áudio travava a conversão por mais de 100 s; agora leva 0,5 s, e há um teste para isso.

## Limites
- A sessão leve de 10 horas levou cerca de 3 minutos e 4 GB para abrir no Audition, com o PC também compilando. A reprodução dela não foi confirmada.
- Efeitos, movimento de pan, largura do estéreo, desafinação dos pedaços e camadas de sono não vão na sessão leve.

## Não verificado
- O seletor de pastas do Windows, escuta humana, instalação por cima da versão atual e Linux.
