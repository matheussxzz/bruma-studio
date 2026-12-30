# Bruma Studio v3.20.0: validação

Feita sobre a 3.19.0. Trata da abertura, da fluidez e de defeitos de interface. A composição e a exportação não mudam.

## Medido (PC de desenvolvimento, cópia de um perfil real, 3.18.0 e 3.20.0 alternadas)

| | 3.18.0 | 3.20.0 |
|---|---|---|
| Abrir até aparecerem as capas (mediana de 5) | 1,15 s | 0,60 s |
| Rolar Projetos: quadros por segundo | 124 | 234 |
| Rolar Projetos: pior quadro | 163 ms | 21 ms |
| Abrir projeto no editor | 1,27 s | 0,38 s |

A primeira abertura cria as miniaturas e levou 0,9 s com o PC livre.

## Causas
- A tela esperava a busca dos dispositivos de áudio (0,5 s) para mostrar os projetos.
- As capas eram as imagens originais, de até 29 MB, lidas na thread da janela.
- Salvar um projeto de 10 horas ocupava a thread da janela por cerca de 90 ms.
- "Desfazer" clicado durante o anterior era descartado.
- A forma de onda de gravações longas lia 240 pontos um a um. Numa pasta na nuvem, cada ponto ainda não baixado custa cerca de 1 s. Oito leituras juntas ficaram de 3,4 a 4,5 vezes mais rápidas.

## Validado
- Suíte completa do motor, do aplicativo, do MCP e do laboratório, sem falhas. Depois dela mudaram só arquivos da interface, cujos 47 testes passaram.
- No executável final: edições seguidas, desfazer rápido, desfazer além da primeira versão e refazer, com a tela igual ao disco.
- ZIP e instalador com os mesmos 9 arquivos da versão portátil. Hashes, ícone, MCP e modo agente conferidos.

## Não verificado
- Composição com gravações ainda não baixadas da nuvem, de ponta a ponta nesta versão.
- Audição humana, exportações de várias horas, instalação sobre a versão anterior e Linux.
