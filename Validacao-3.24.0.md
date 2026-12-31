# Validação da 3.24.0

Testes no Windows 11, com uma cópia do histórico do usuário. Projetos reais foram só lidos.

## O que mudou
- A IA que escreve os três títulos e os cinco atos recebe os 12 títulos mais recentes e 8 acontecimentos sonoros recentes.
- O Bruma confere a resposta: mesmo verbo de abertura dos 8 últimos vídeos, mesmas duas primeiras palavras dos 30 últimos ou dois dos três títulos com o mesmo verbo. Havendo repetição, pede títulos novos uma vez, só por texto.
- O título do mapa de camadas passa pela mesma conferência.
- Áudios do projeto: o Diretor aceita uma lista de gravações, e a composição, a variação e os agentes usam só elas. A IA recebe a lista e escreve títulos, atos e mapa a partir dela.

## Resultados
- 10 cenas reais com GPT-6.2-Sol, sem e com o histórico. Títulos que abriam como um vídeo recente: 23 de 30 antes, 0 de 27 depois.
- Uma das 10 cenas falhou na rodada com histórico ("Faltam os títulos"). Repetida quatro vezes, funcionou nas quatro; em duas delas a primeira resposta da IA foi "Imagem indisponível" e a segunda tentativa resolveu.
- Áudios do projeto, com um acervo sintético de 28 gravações: 5 marcadas, as 5 tocaram e nenhuma de fora entrou, nem quando o mapa e a cena citavam outras. O mesmo na variação. Com 20 marcadas em 10 minutos, as 20 tocaram. A mesma gravação não toca em duas faixas ao mesmo tempo.
- Gravações já publicadas em outro vídeo: a composição sai e o relatório continua reprovado. Só trovões, ou uma gravação que saiu do acervo: erro que diz o motivo.
- Narrativa em 2 cenas reais com Claude Sonnet 5.5: os textos citaram só sons das gravações marcadas. Uma das 4 gravações da primeira cena (coruja distante) não apareceu no texto.
- Pela janela do programa final, com uma cópia dos dados: 5 gravações reais marcadas, 5 no áudio de 10 minutos, nenhuma de fora.
- Mapa de camadas pela IA (Claude Sonnet 5.5), com as mesmas 5: todas as camadas usam gravações marcadas; a IA deixou uma de fora e o motor a encaixou.
- Suíte completa sem falhas: 201 testes do motor, 34 do aplicativo, 4 do MCP, 41 da interface e os 30 casos do laboratório. Depois dela mudou só um trecho do pedido do mapa à IA, e os testes do aplicativo foram repetidos.
- A lista de gravações do Diretor passou a alcançar subpastas mais fundas (551 de 551, antes 545).

## Limites
- Os três títulos de uma mesma cena ficaram um pouco mais parecidos no vocabulário (0,35 antes, 0,42 depois).
- As cenas do teste não enxergavam umas às outras, e "Acomode-se" abriu 5 dos 9 primeiros títulos. No uso normal, cada vídeo novo entra no histórico.
- A visão local (Qwen) não recebe o histórico.
- A visão local (Qwen) recebe os áudios marcados só pelos nomes, até cerca de 700 letras.
- A IA ainda pode citar na narrativa um detalhe da foto que nenhuma gravação tem, como a água caindo da borda do telhado.

## Não verificado
- Escuta humana, narrativa com áudios marcados usando GPT-6.2-Sol (conta sem créditos no dia do teste), exportação e projetos de várias horas com áudios marcados, modo Multi-IA completo pela janela, outros modelos, instalação por cima da versão atual e Linux.
