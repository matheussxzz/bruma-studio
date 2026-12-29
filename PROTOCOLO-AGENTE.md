# Modo agente do Bruma Studio · protocolo 1

Permite que outro programa crie áudios pelo Bruma, sem janela. Quem usa hoje: o agente Sound Designer do LOFTPIX STUDIO.

## Descobrir

Ao lado de `Bruma Studio.exe` fica `bruma-agente.json`:

    {"protocolo":1,"versao":"3.17.0","exe":"Bruma Studio.exe","argumento":"--agente","acoes":["estado","criar","variar","ajustar","abrir","canal","exportar","acompanhar"]}

Leia o arquivo antes de executar. Versões sem ele (até a 3.10) abririam a janela.

## Chamar

    "Bruma Studio.exe" --agente C:\caminho\pedido.json

O pedido é um JSON em UTF-8. A resposta sai na saída padrão, um JSON por linha, e termina com `resultado` (código 0) ou `erro` (código 1). Encerre a leitura nessa linha: o Encoder continua aberto e pode manter o canal de saída preso. Ignore tipos e campos que não conhecer. `BRUMA_DATA_DIR` aponta para outro perfil, como na janela.

| acao | campos | resultado |
|---|---|---|
| `estado` | | versao, canais (id, nome, idioma, assinatura, hábitos e conteúdos já feitos), bases, sensacoes, ia, acervo |
| `criar` | imagem (imagem, ou vídeo de até 15 s), canal, tema, duracoes[] em segundos, bases[], sensacoes[], direcao, regras, titulos_usados[] | projeto, titulo, titulos, narrativa, duracao, alvo_lufs, camadas, originalidade, narrativa_conferida, resumo, linha_do_tempo (nome, funcao, muda, trechos em segundos), capitulos_previstos |
| `variar` | projeto | o mesmo de `criar`, com outra tomada no mesmo projeto |
| `ajustar` | projeto, texto | o mesmo de `criar`, depois de aplicar o pedido em texto na mistura |
| `abrir` | projeto | o mesmo de `criar`, como o projeto está agora, e aberto: a janela mostrou o projeto na timeline |
| `canal` | nome, idioma, assinatura, evitar | id, novo. Se o nome já existe, devolve o canal que há |
| `exportar` | projeto, pasta | mp3, bytes, medida (LUFS e pico real do arquivo inteiro), capitulos |
| `acompanhar` | projeto, tarefa | o mesmo de `exportar` |

Todo pedido leva `"protocolo":1` e `"acao"`.

Linhas intermediárias: `etapa` (etapa, texto, pct), `direcao` (conceito, orientacao, base, sensacao, duracao), `narrativa` (titulo, titulos, narrativa), `projeto` (projeto, projeto_id), `tomada` (o projeto como está no Bruma na hora de exportar), `tarefa` (número na fila do Encoder) e `aviso`.

## Regras

- O projeto aberto na janela, o projeto ativo do MCP e os ajustes não são alterados. A exceção é `abrir`, que troca o projeto da janela. Se houver um Novo projeto pela metade, a troca espera, e `aberto` volta falso depois de 30 segundos.
- As IAs são as escolhidas nos Ajustes do Bruma. Um modelo que só funciona por MCP não atende.
- Se a mixagem falhar depois da linha `projeto`, o projeto fica no Bruma. `variar` tenta outra tomada sem refazer o título e a narrativa.
- Durante `criar`, escrever `cancelar` na entrada padrão interrompe e descarta a tentativa.
- A exportação é do Bruma Encoder. Fechar quem chamou não a interrompe: guarde `tarefa` e use `acompanhar`. Para cancelar, use a janela do Encoder.
- `exportar` não para por originalidade reprovada: envia um `aviso` com o motivo e o campo `originalidade`. A decisão é de quem chamou.
- `exportar` cria uma subpasta nova na pasta do vídeo e nunca substitui um arquivo.
