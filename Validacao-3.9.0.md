# Bruma Studio v3.9.0: melhorias e validação

## Base da chuva
- **Erro corrigido.** "Relaxe à janela com chuva forte no telhado de metal" saía com gravação de janela: a tela escolhia o arquivo pela posição do ouvinte. Agora uma única regra do motor lê onde a chuva bate, e a tela não escolhe mais o arquivo.
- **Escolha ao criar.** Em Novo projeto: Automática, Telhado, Janela, Barraca, Carro, Asfalto, Folhas e mata ou Chuva aberta. A escolha vence o título, a narrativa e a imagem. Também dá para ouvir as gravações do acervo e fixar uma.
- O nome do arquivo vale mais que a pasta: gravações de barraca guardadas na pasta de telhado não entram mais como telhado.
- "Chuva forte" no título não vira mais mixagem suave por causa de palavras calmas da narrativa.

## Narrativa
A IA recebe a base escolhida e descreve, em cada trecho, o material, o ritmo e o lado, com uma fonte de som diferente ao fundo.

## Timeline
- Alt+arrastar copia também uma camada de sessão inteira. A cópia que passa do fim é aparada; antes era descartada sem aviso.
- Botão direito no clipe: copiar, colar aqui, repetir na camada (número de cópias e intervalo, ou até o fim), 2 dB a mais ou a menos e excluir. Na camada: duplicar.
- Ctrl+D duplica a seleção. Clipes muito curtos aceitam clique até 5 pixels ao lado.

## Sugestões de camadas
"+ Nova" abre com ideias do acervo que combinam com a cena, que o projeto ainda não toca e que os vídeos anteriores usaram pouco, com Ouvir e Adicionar. "Pedir ideias à IA" usa o modelo do Chat, que só pode escolher gravações do acervo. O volume é calculado em relação à base.

## Validação
- Motor: 134 testes sem falhas e 2 ignorados. Aplicativo: 17 e 7 ignorados. MCP: 4. Interface: 15. Os ignorados dependem de contas de IA ou de projeto real.
- Recomposição de cópias de projetos reais de telhado, janela, carro, barraca, asfalto, riacho e cabana: base correta e originalidade aprovada em todos.
- Narrativa e sugestões testadas com uma chamada real cada, pelo Codex.
- Interface conferida no navegador, com dados simulados.

## Não verificado
- O aplicativo não foi instalado nem aberto no Windows, e não houve audição humana.
- Alt+arrastar foi testado com eventos simulados. O botão Repetir… e o botão direito não dependem do Alt.
- Análise pelo Claude: o login do Claude Code neste computador expirou.
- A narrativa com o Qwen local não foi testada com as instruções novas.
