# Bruma Studio v3.12.0: aprovação pela timeline e validação

## O que mudou
- Modo agente: `abrir` (mostra o projeto na timeline da janela), `ajustar` (pedido em texto na mistura) e `canal` (cria ou acha um canal). A revisão devolve `linha_do_tempo` e `capitulos_previstos`. `exportar` informa antes a `tomada` que vai renderizar.
- `bruma-agente.json` lista as `acoes` aceitas. O protocolo continua 1: quem usava a 3.11 não muda nada.

## Validado
- Aplicativo: 26 testes sem falhas e 9 ignorados. Interface: 21. O motor e o MCP não mudaram desde a 3.11.0, e não foram testados de novo.
- `abrir` lendo a tela da janela: com ela fechada (2,7 s até a timeline), com ela aberta em outro projeto (0,8 s) e com um Novo projeto pela metade (não troca, devolve `aberto: false` depois de 30 s).
- Fluxo real pelo chat do LOFTPIX, com o Codex e um perfil de teste: imagem e pedido de 30 minutos, título, narrativa e 6 camadas em 5 min 38 s; ajuste em texto ("mais um trovão bem longe") em 21 s; aprovação e renderização.

## Não verificado
- Audição humana.
- Áudio de 9 ou 10 horas pelo modo agente.
- O ajuste com hora marcada não é exato: pedido "por volta de 10 minutos", o trovão entrou aos 13.
- Abrir um projeto antigo, com gravações nunca abertas neste perfil, pode levar minutos: as formas de onda são lidas do Google Drive na primeira vez. Projeto criado pelo agente já sai pronto.
