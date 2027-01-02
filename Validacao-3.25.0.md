# Validação da 3.25.0

Testes no Windows 11, com uma cópia dos dados do usuário. Projetos reais foram só lidos.

## O que mudou
- Tela branca ao gerar o áudio: um `<style>` no `index.html`, desde a 3.20.0, fazia o Tauri pôr um nonce na política de segurança, e o navegador bloqueava o estilo da tela de andamento. O `<style>` saiu e um teste impede que volte.
- A montagem começa sem esperar a IA da direção do som. A espera virou opção no Diretor, desligada por padrão. Vale também para Nova variação e Refazer.

## Resultados
- Dois projetos reais do usuário na 3.24.0: 71 e 111 segundos esperando a IA; 12 e 18 segundos montando.
- Tela de andamento reproduzida branca na 3.24.0 e normal na 3.25.0, 0,9 s depois do clique.
- Com GPT-6.2-Sol como diretor e a espera desligada: projeto de 10 minutos montado em cerca de 20 segundos, com o disco livre e gravações em cache. Com o disco sobrecarregado por outros programas, levou de 83 a 197 segundos.
- Projeto de 7 horas: 3 min 51 s do clique até ficar pronto, com o disco sobrecarregado por outros programas. Não exportado. (Uma edição anterior deste documento dizia 4 segundos: era erro de medição.)
- Nova variação de 10 minutos: pronta em 22,5 segundos, sem chamar a IA.
- Exportação de 10 minutos com "Guardar os áudios usados": WAV, MP3 e M4A, com 11 gravações copiadas, idênticas às do acervo. WAV em -18,3 LUFS (alvo do projeto -18,4) e pico de -3,2 dBTP. O mesmo teste foi repetido na 3.24.0 e no pacote final da 3.25.0.
- Com a opção de esperar a IA marcada: o GPT-6.2-Sol decidiu a direção em 79 segundos, com a tela de andamento visível, e o áudio foi montado em seguida.
- ZIP e instalador conferidos: 9 de 9 arquivos iguais aos da versão portátil, 7 de 7 hashes.
- Suíte completa sem falhas: 201 testes do motor, 34 do aplicativo, 4 do MCP, 42 da interface e os 30 casos do laboratório.
- Instalação por cima da 3.24.0: versão anterior removida, 9 de 9 arquivos iguais ao pacote e nenhum dado alterado.

## Limites
- Sem a espera, os volumes, as posições e os pequenos eventos são decididos pelo motor, não pela IA.
- Gravações que só existem no Google Drive ainda precisam ser baixadas antes da montagem.

## Não verificado
- Escuta humana, exportação de várias horas e Linux.
