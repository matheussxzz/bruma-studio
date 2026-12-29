# Bruma Studio v2.17.0 · 12 de dezembro de 2026

## Resultado

155 testes aprovados, incluindo 119 do motor, 13 do aplicativo, 4 do MCP, 17 de scripts e interface e 2 opcionais com dados locais. Sete testes de IA externa não foram executados. Os oito arquivos do portátil foram comparados por SHA-256 com os extraídos do ZIP e do instalador. O MCP informou a versão 2.17.0.

## Bruma Encoder

O teste abriu o Studio com perfil isolado e enviou um MP3 com o Encoder inicialmente fechado. O Windows criou um segundo processo. Durante a exportação, alteramos o ganho no mixer, restauramos o valor e usamos Fila. Conferimos que havia uma única instância do Encoder. Após a saída do Studio, o Encoder terminou a exportação de um minuto a 320 kbps, estéreo e 48 kHz.

Em outro teste, enviamos duas tarefas e cancelamos a que estava aguardando. A primeira foi concluída. O histórico diferencia tarefas concluídas, canceladas, interrompidas e com erro. A recuperação de uma tarefa interrompida exige novo envio. O Studio grava uma cópia da mixagem, mas o Encoder ainda precisa de acesso às gravações originais e à capa.

## Desempenho

Na cópia de um projeto de dez horas com sete faixas e loop de três minutos, medimos a partir do envio até o mesmo ponto de progresso, com cache local de áudio disponível. Em ambos os casos, o MP3 estava configurado para 320 kbps. Os tempos incluem a calibração inicial.

| Áudio processado | v2.16.0 | v2.17.0 |
|---|---:|---:|
| 2 segundos | 4,17 s | 5,14 s |
| 2 min 22 s | 14,02 s | 8,82 s |

A redução de 37% se refere ao segundo ponto de medição. Interrompemos as exportações após cerca de três minutos de áudio. A duração total de uma exportação de dez horas não foi medida. Os tempos variam com o acervo, o processador e as outras tarefas em andamento.

Num teste separado de um minuto, os MP3s das duas versões tiveram o mesmo SHA-256 após decodificação em PCM pelo FFmpeg. A medição final passou de loudnorm para ebur128 com pico verdadeiro e usa loudnorm como alternativa. O novo medidor informa décimos e pode exibir pequenas diferenças mesmo com áudio idêntico. Nesse exemplo, a leitura passou de −20,1 LUFS e −1,45 dBTP para −19,9 LUFS e −1,4 dBTP.

---

# Bruma Studio v2.16.0 · 12 de dezembro de 2026

## Resultado final

Passaram 153 testes, sem falhas na rodada final. Foram 118 do motor, 12 do aplicativo, 4 do MCP, 17 da interface e dos scripts e 2 opcionais executados separadamente com dados locais (exportação SESX e diagnóstico de seleção do Diretor). Os testes interativos do executável são adicionais. Sete testes de provedores externos ficaram fora da contagem. A revisão usou o motor interno, sem chamadas pagas.

## Ganho individual das faixas

A versão 2.15.0 exibia +12 dB como máximo, mas a validação nativa recusava ganhos acima de +6 dB. No teste de reprodução do problema, a primeira faixa voltou de +12 para −2 dB. A área de interação tinha 6 px de altura. No tamanho normal ela passou para 22 px, incluindo o círculo inteiro.

![Seis ganhos ajustados em janela compacta](Ganho-v2.16.0.png)

### Como conferir no Windows

1. Abra uma sessão com várias faixas em um perfil de teste. Com a reprodução parada, arraste o primeiro ganho para a direita até +12 dB. Solte fora do controle. Verifique o número e a posição no mixer.
2. Pressione a seta para a esquerda para chegar a +11,9 dB. Digite −7,5 usando o sinal de menos do teclado e confirme com Enter. Tente 12,1 e verifique a mensagem de limite. Use Esc para cancelar a edição de outro valor.
3. Use Desfazer e Refazer. Faça um arraste durante a reprodução e confirme que o histórico registra o gesto uma vez. Digite +8,5 e reabra o projeto em outro processo para conferir a gravação em disco.
4. Ajuste seis faixas em sequência, confira os valores em janela compacta e teste M, S e panorama. Verifique os dois extremos do mixer vertical e o duplo clique para zerar.

No teste com WAV e calibração ativa, a passagem de +6 para +12 dB elevou o sinal individual em 6 dB. A normalização da saída continua usando a meta de LUFS. O controle de ganho altera a relação entre as camadas.

## Criação, variação e entrega

Com o motor interno e um catálogo de 551 gravações, testamos imagem, duração, orientações adicionais, loop e cancelamento com preservação dos campos. Ao concluir, a timeline abriu automaticamente. A cena de uma hora e sua variação tinham seis faixas cada, com 27 e 30 clipes. As listas de seis gravações não se repetiram entre os dois projetos. Esse resultado vale para o cenário testado.

Avaliamos o Diretor com pedidos de exclusão, frequência de eventos, sensações, seleção de sons, alterações pelo chat e análise de um plano salvo. Em ambiente simulado, verificamos as respostas da interface a pasta inacessível, fila indisponível e falta de espaço. Os testes de janela incluíram atalhos durante diálogos, foco, Escape e edição da duração.

Para o teste do Audition, exportamos um minuto em SESX e validamos o XML e os quatro WAVs estéreo de 24 bits a 48 kHz. Uma faixa de 53 segundos corresponde a uma região parcial. A abertura no Adobe Audition não foi testada.

## Pacote e sessão restaurada

A cópia com a pasta renomeada aparecia na lista, mas tentava abrir o caminho antigo. Depois da correção, a mesma cópia abriu no portátil e passou pela fila com o ganho de +8,5 dB. A exportação de 60 segundos gerou WAV de 24 bits, MP3, AAC em M4A e capítulos. A fila informou −19,9 LUFS e −1,30 dBTP. FFprobe confirmou áudio estéreo a 48 kHz e o FFmpeg decodificou os três arquivos até o fim.

O ZIP e o instalador passaram na verificação do 7-Zip. Comparamos os sete arquivos distribuídos com os arquivos do portátil, incluindo FFmpeg, por SHA-256. Conferimos os ícones do instalador, do aplicativo e da janela em 16 e 32 px. O servidor MCP respondeu com a versão 2.16.0.

No executável extraído do instalador, o teste detectou mudanças nas duas camadas animadas do Início. Uma cópia de uma sessão anterior abriu com oito faixas e 32 clipes. Testamos reprodução, pausa e retorno do mixer. O instalador não foi executado sobre a instalação pessoal.

---

# Bruma Studio v2.15.0 · 12 de dezembro de 2026

## Como reproduzir e verificar a correção

1. Abra o executável com um perfil de teste e gravações indexadas. Confirme que a chuva muda mesmo com o ponteiro parado. Mova o ponteiro dentro da paisagem e verifique o deslocamento da montanha e da cabana.
2. Crie uma sessão com o motor interno, abra Ver progresso e cancele. Confira a preservação de imagem, título, narrativa e duração ao voltar. Gere novamente e deixe o cartão concluir sem clicar.
3. Quando chegar a 100%, confirme que os três controles estão visíveis e que o editor aparece em cerca de dois segundos. Confira no editor a duração, o número de faixas e o desenho dos clipes. Repita com Nova variação e confirme que o identificador do projeto mudou.
4. Desative Animações, chuva e névoa em Ajustes. Na v2.14.0, pausar a animação de entrada deixava as ações transparentes. Na v2.15.0, a opacidade calculada dos três botões foi 1. Use Ouvir prévia e pause antes de escolher Abrir no editor.
5. Teste silenciar, desfazer, refazer, panorama, inspetor, fila e retorno ao editor. Compare os arquivos edl.json antes e depois de uma atualização da instalação Windows.

## Resultados

Abertura automática verificada em criação e variação independentes. Reprodução confirmada pelo avanço do relógio e sinal no medidor. Em uma cópia isolada de uma sessão com oito faixas, a exportação de 60 s produziu um arquivo SESX e quatro arquivos WAV estéreo PCM de 24 bits a 48 kHz. O XML foi lido e os formatos foram verificados por ffprobe. Não foi verificada a abertura no Adobe Audition.

Passaram 111 testes do motor, 12 do aplicativo, 4 do MCP e 14 de edição com Node. O teste de exportação SESX de um minuto foi executado separadamente, totalizando 142 aprovações. Oito testes opcionais ficaram de fora, sete de provedores externos e um diagnóstico que requer designer-plan.json. O instalador e o ZIP passaram no teste de integridade. As seis somas SHA-256, ícones, versão do executável e handshake do MCP foram verificados. A atualização local preservou os hashes das cinco timelines. Não foram feitas chamadas a provedores pagos nem medição física de FPS.

---

# Bruma Studio v2.14.0 · 12 de dezembro de 2026

O teste de interface usou uma cópia isolada de projetos e acervo no WebView2. A primeira execução revelou um erro de inicialização na busca de categorias. Após a correção, foram conferidos o [Início](Capturas%202.14.0/inicio.png), o [miniplayer](Capturas%202.14.0/player.png), [Ajustes](Capturas%202.14.0/ajustes.png), [Projetos](Capturas%202.14.0/projetos.png), [Acervo](Capturas%202.14.0/acervo.png), filtro sem resultados, tema claro, [barra recolhida](Capturas%202.14.0/mini.png) e [Novo projeto](Capturas%202.14.0/novo.png). A chuva usa o relógio da tela e limita o redesenho em monitores de alta frequência. A taxa física depende do equipamento.

Passaram 111 testes do motor, 12 do aplicativo e 8 da edição multipista. Nove casos nativos estavam marcados para serem ignorados. O teste do cofre com chave fictícia passou na sessão do Windows após erro 1312 no sandbox. A composição de dez horas foi concluída em perfil de teste. Com histórico de gravações protegidas, houve recusas pelo limite de reuso. O instalador e o ZIP passaram no teste de integridade.

---

# Bruma Studio v2.13.0 · Validação em 12 de dezembro de 2026

No executável com perfil isolado e 551 gravações, o teste cancelou uma criação e gerou uma cena de 10 horas. A [transição a 71%](Capturas%202.13.0/transicao.png) chegou à [conclusão](Capturas%202.13.0/pronto.png). O relógio ficou em 0:28 enquanto o gradiente do ícone girava. A [prévia](Capturas%202.13.0/ouvir.png) iniciou e pausou. Refazer gerou uma [variação](Capturas%202.13.0/var.png) com ID distinto e o [editor](Capturas%202.13.0/editor.png) abriu seis faixas com duração total de 36.000 segundos.

Os 24 quadros amostrados do vídeo mostram a conclusão. O ritmo intermediário segue os eventos de geração. A cadência do WebView em teste não garante 60 fps na tela física.

Passaram os oito testes de multitrack, a verificação dos ícones de janela em 16 e 32 pixels, a inicialização MCP 2.13.0, a integridade do instalador e ZIP e os seis hashes SHA-256.

---

# Bruma Studio v2.12.0 · Validação do Diretor de som

12 de dezembro de 2026 · Windows x64 · Tauri, React, TypeScript e WebView2

## O que mudou

O percentual desliza até o último valor confirmado e espera o próximo evento. Uma barra parada pode indicar trabalho em andamento. O relógio continua mostrando o tempo decorrido. A opção **Ver progresso** reúne etapas, medições e o log do motor. Para cancelar, confirme no painel. Esc volta ao progresso.

**Neste computador, o WebView2 informou transparência reduzida ativa.** O aplicativo respeita essa preferência. Para ver as animações, a transparência e o movimento precisam estar permitidos no Windows e nos ajustes do Bruma. Os testes com vidro usaram uma preferência temporária da sessão de teste. Nenhuma configuração pessoal foi alterada.

[Criação com efeitos](Capturas%202.12.0/vidro.png) · [Etapas](Capturas%202.12.0/etapasVidro.png) · [Log](Capturas%202.12.0/logVidro.png) · [Transparência reduzida](Capturas%202.12.0/progresso.png)

## Dados e ações

| Elemento | Origem |
| --- | --- |
| Cabeçalho e relógio | Título do pedido, etapa da mensagem e instante inicial da operação |
| Barra e percentual | progress_pct em oito intervalos proporcionais. O editor pronto confirma os 100% |
| Situação | Mensagem mais recente do motor ou condição de espera, erro ou cancelamento |
| Reuso e distância | Relatório de originalidade ou mensagem nativa do auditor |
| Loudness alvo | Projeto de edição ou alvo informado durante o planejamento |
| Etapas | Histórico de mensagens reconhecidas com tempo decorrido e descrição. Atualizações consecutivas da mesma etapa ficam agrupadas |
| Log | Data, hora, tipo, agente, etapa, mensagem integral e resumo da mudança quando fornecido |
| Rodapé | Tentativa, variação, faixas, frequência e duração quando disponíveis |
| Ações | Cancelamento nativo da criação ou da variação, continuação manual via MCP, retorno ao formulário em caso de erro e abertura do editor pelo fluxo existente |

Os três indicadores mostram — enquanto o dado não chega. A rolagem acompanha novas mensagens apenas perto do fim. Os segmentos e as linhas de etapa são somente leitura. O botão de confirmação bloqueia cliques repetidos. Não foi acrescentado áudio de demonstração, aviso sonoro ou tempo de espera para abrir o editor.

## Desempenho

1. A máscara recorta a borda de 1,5 px. Um pseudo-elemento gira o gradiente por transformação em 7,5 s ou 18 s na conclusão.
2. Duas camadas radiais pré-coloridas fazem a transição da aurora por opacidade.
3. A entrada do cartão usa somente transformação e opacidade.
4. O reflexo de 560 px segue o cursor por interpolação de 0,14. A atualização para a menos de 0,15 px do alvo ou quando o cursor sai.
5. Nove barras usam animações CSS de escala vertical, com amplitudes, atrasos e durações próprios.
6. A chuva agrupa 54 gotas em três desenhos por quadro, com cores em cache, escala máxima de 1,5 e intervalo limitado a 50 ms.
7. A onda usa gradiente em cache e ResizeObserver com espera de 150 ms. Ao fechar a gaveta o desenho contínuo cessa.
8. A troca de título e situação depende de mudanças no texto. A marca final usa classes CSS sem leitura forçada de largura.
9. Os eventos são agrupados por quadro. A interpolação exponencial usa fator 10 e encerra com diferença abaixo de 0,0005. O relógio tem atualização independente.
10. O desfoque padrão é de 22 px, com preferência global quando configurada. O filtro fica no cartão e nos painéis de dica e confirmação visíveis. A pausa de efeitos respeita foco de visibilidade, minimização e redução de movimento ou transparência. O encerramento libera observadores, relógio, eventos e animações.

## Evidências

- Com o mesmo título a 71%, em 1440 × 900, os sete retângulos medidos tiveram as mesmas coordenadas e dimensões arredondadas do HTML. O cartão mediu 660 × 320 px. [Referência](Capturas%202.12.0/referencia.png) e [componente](Capturas%202.12.0/comparacao.png).
- O teste isolado de 480 × 630 não teve estouro horizontal nos modos [claro](Capturas%202.12.0/light.png), [opaco](Capturas%202.12.0/opaque.png) e [erro](Capturas%202.12.0/error.png). O erro foi exercitado apenas no componente, sem provocar falhas nos serviços de produção.
- O contador de callbacks pendentes registrou um com a gaveta fechada, dois com ela aberta, zero em modo opaco e zero após desmontar durante a animação. A onda parou de desenhar após fechar.
- No executável em 1280 × 720, com uma cópia de catálogo de 551 gravações, foram verificados Tab e Esc na confirmação, cancelamento, conservação dos campos, dica de segmento, leitura das etapas e do log, nova geração de dez horas e abertura do editor a 100%.
- Com efeitos ativos em sessão isolada, a amostra de 2,2 s durante a criação registrou intervalo de 4,3 ms no percentil 99 das chamadas de animação. A medição não certifica os quadros apresentados pelo monitor nem o desempenho sob saturação simultânea de CPU, disco e rede.
- TypeScript, Vite e Cargo concluíram a compilação. O projeto não tem script de lint. Foram executados node --check nos módulos alterados, git diff --check e oito testes do multitrack. Permanecem dois avisos da dependência cpal e o aviso de tamanho do módulo 3D opcional.
- O 7-Zip aprovou instalador e ZIP. Os seis hashes foram recalculados. O executável corresponde ao testado. Programa, instalador e MCP informaram 2.12.0. Os ícones do pacote e os dois tamanhos da janela foram verificados. [Captura do executável a 71%](Capturas%202.12.0/transicaoVidro.png).

## Histórico local

A branch ui/diretor-som-liquid-glass deriva do ponto 4a1832a, preservado em snapshot/bruma-2.11. O diff não alterou engine, mcp-bridge, src-tauri/src, ui/src/ipc ou ui/src/stores. A configuração Tauri e os manifestos receberam a versão. Os arquivos de simulação, atalhos de demonstração, navegação artificial de etapas e geração de áudio de exemplo estão ausentes do carregamento.

| Etapa | Arquivos |
| --- | --- |
| b6e589a · Versão | Cargo.toml, Cargo.lock, tauri.conf.json, package.json, package-lock.json, installer.nsi, guias e arquivos de leitura |
| 2746ae1 · Palco | Glass.tsx, appearance.ts, director.html, director.js e directorAtmosphere.js |
| 64a2c52 · Indicadores | director.html, director.js e directorProgress.js |
| 53c6282 · Gaveta | DirectorStage.tsx, director.d.ts, director.html, director.js e directorDrawer.js |
| Polimento e validação | DirectorStage.tsx, director.html, directorProgress.js, remoção do antigo DirectorCanvas.tsx, Novidades.md, Validacao.md, capturas e SHA256.txt |

Para voltar ao código anterior com a árvore limpa, execute `git switch snapshot/bruma-2.11`. Os pacotes ficam fora do Git. A pasta Bruma Studio v2.11.0 continua disponível para executar a versão anterior.

---

# Bruma Studio v2.11.0 · Diretor de som, ícone e controles

12 de dezembro de 2026 · Windows x64 · WebView2 · [Notas da versão](Novidades.md)

## Comparação com o arquivo enviado

As versões baixada e colada do HTML v1.7.0 coincidem após normalizar as quebras de linha. A implementação incorpora a estrutura e o CSS do cartão e as rotinas originais de chuva, reflexo, barras, onda, marca de conclusão e transição de texto. O aplicativo fornece o tema e os dados da sessão. Os botões de simulação de tempo da demonstração ficaram de fora. Clicar em um segmento abre a etapa correspondente.

[HTML de referência a 71%](Capturas%202.11.0/referencia.png) · [Componente com os mesmos dados](Capturas%202.11.0/comparacao.png) · [Executável com projeto de teste](Capturas%202.11.0/cross.png)

No Chrome em 1440 × 900, com a mesma descrição e 71% de avanço, os sete retângulos medidos em pixels CSS arredondados coincidiram em posição e tamanho.

| Elemento | X | Y | Largura | Altura |
| --- | ---: | ---: | ---: | ---: |
| Cartão | 390 | 281 | 660 | 320 |
| Ícone animado | 422 | 311 | 62 | 62 |
| Título da etapa | 502 | 334 | 472 | 36 |
| Descrição | 422 | 395 | 453 | 44 |
| Barra | 422 | 461 | 596 | 19 |
| Status | 422 | 492 | 596 | 21 |
| Rodapé | 422 | 537 | 596 | 38 |

A chuva varia com a semente aleatória. O título real pode quebrar em outro número de linhas. O relógio acompanha o trabalho do motor. Durante etapas longas a barra avança por estimativa até um limite inferior ao próximo marco. Os 100% exigem conclusão real.

## Execução nativa

O Bruma foi aberto em perfil isolado com catálogo de 551 gravações. Foram exercitados o editor, a nova variação, o [painel de etapas](Capturas%202.11.0/drawer.png), a confirmação de cancelamento, a opção de continuar e o retorno à sessão. O teste de conclusão confirmou os 100%, a abertura de uma sessão com novo identificador e a preservação do hash da edição original após concluir e ao cancelar.

Em duas janelas de 4,5 s na versão final, o navegador registrou 533 e 873 posições distintas da barra. O percentil 99 do intervalo entre chamadas de animação foi de 4,3 ms em ambas. O maior intervalo medido foi de 12,4 ms. As medições são amostrais e não certificam cada quadro apresentado pelo monitor.

## Ícones e ganho

A consulta WM_GETICON à janela do próprio aplicativo em execução devolveu a marca do Bruma nos tamanhos [16 × 16](Capturas%202.11.0/pequeno.png) e [32 × 32](Capturas%202.11.0/grande.png). Foram conferidos os ícones extraídos do executável e do instalador. O teste não altera atalhos fixados nem o cache do Explorer.

![Ganho e panorama](Capturas%202.11.0/slider.png)

A primeira captura do editor mostrou o centro vertical dos dois círculos e das duas linhas em y = 16,5 px no recorte. Os oito testes automatizados do multitrack passaram.

## Distribuição

O programa, o instalador e a resposta de inicialização do MCP indicam 2.11.0. O 7-Zip validou o [instalador](../1%20-%20Instalador/Bruma-Studio-v2.11.0-x64.exe) e o [ZIP portátil](../Bruma-Studio-v2.11.0-portatil.zip). Os [seis hashes](../SHA256.txt) conferem, incluindo o executável testado. A instalação existente foi preservada.

---

# Bruma Studio v2.10.0 · Validação

12 de dezembro de 2026 · Windows x64 · [Revisão de produto](Revisao.md) · [Guia](Guia.md)

O ensaio usou o executável de produção com WebView2, perfil separado e cópia do catálogo de 551 gravações. Os testes trabalharam na pasta de controle de qualidade. A pasta da v2.9.0 e os dados instalados foram preservados.

## Interface e composição

- **Início** — conferência da versão e do acervo, consulta a Projetos e busca por cabana.
- **Novo projeto** — exemplo de cabana, imagem local, sugestão automática de título e narrativa, ajuste para 0 h e 15 min, retorno a 10 h e seleção de loop dos 3 minutos finais. A montagem cancelada preservou os 36 valores comparados, incluindo a referência da prévia e a sensação selecionada.
- **Diretor** — cancelamento durante a composição, nova tentativa e criação de sessão de 36.000 segundos. A primeira sessão de teste teve seis faixas, pico de −7,4 dBTP e medição interna de −17,7 LUFS na amostra de diagnóstico.
- **Variação** — cancelamento antes de salvar e nova tentativa concluída. O identificador e a semente mudaram. Título, narrativa, duração, sensação e loop coincidiram. O SHA-256 do arquivo edl.json original permaneceu idêntico depois de cancelar e depois de concluir. A primeira comparação encontrou nove gravações adicionais e aprovação interna de originalidade nas duas sessões. O reuso máximo reportado frente ao histórico foi de 7,39% e 19,29%, respectivamente. Esses números dependem do acervo e do histórico.
- **Multitrack** — na sessão de controle, a primeira faixa passou de 5 para 6 segmentos com Ctrl+K. Alt+→ moveu a parte direita um segundo. Dois comandos de desfazer recuperaram a posição e a contagem iniciais. Esc seguido de Delete conservou a contagem. O teste também acionou o mixer, o inspetor, a reprodução e a parada.
- **Automação e extensão** — camada de chuva forte de 0 a 18.000 s, com ganho relativo de 0, −8 e 0 dB no início, no meio e no fim. A extensão de cinco minutos levou o fim a 18.300 s.

## Nova passagem com o executável entregue

A segunda composição de dez horas usou seis faixas. O relatório registrou as exclusões de trovão e carro, com −19,9 LUFS e −7,9 dBTP na avaliação de áudio. A variação incorporou sete outras gravações. As duas passaram pelo auditor, com 20,22% e 18,28% de reuso máximo em relação ao histórico de teste. O arquivo de edição da primeira sessão conservou o mesmo hash. No editor, a comparação da estrutura completa de edição antes e depois de Esc e Delete também confirmou que nada foi removido.

## Áudio

O Bruma-MCP renderizou o intervalo de 4h59min55s a 5h00min05s da sessão de controle após a extensão. A auditoria de áudio e transições foi aprovada.

| Indicador | Resultado |
| --- | --- |
| Loudness integrado da amostra | −17,3 LUFS |
| Pico verdadeiro | −4,5 dBTP |
| Correlação de fase | 0,53 |
| Maior diferença nas emendas auditadas | 0,5 dB |

## Desempenho e limites do ensaio

Na primeira passagem nativa, cada medição de requestAnimationFrame durou cerca de 2,2 s em 1440 × 900. O percentil 99 do intervalo foi de 4,3 ms no Início e em Novo projeto, 4,4 ms no Diretor e 4,3 ms no editor parado e durante a reprodução. O maior intervalo entre essas amostras foi de 16,6 ms. A meta de 60 quadros por segundo corresponde a cerca de 16,67 ms por quadro. O método mede chamadas do navegador. Para confirmar cada quadro apresentado no monitor seria preciso medir a apresentação pelo compositor do Windows.

Com a compilação do MCP e o empacotamento em paralelo, a segunda passagem pelo Diretor durante a criação registrou três intervalos acima de 16,8 ms, com pico de 133,4 ms. Quando esses trabalhos terminaram, três amostras de 2,2 s no Diretor durante a geração de uma variação registraram máximos de 4,6, 16,7 e 4,3 ms. O percentil 99 foi de 4,3 ms nas três. O estágio da montagem e a carga da máquina variaram entre os ensaios. Esses dados não isolam uma causa para os atrasos.

A verificação separada de layout do formulário, em navegador com dados simulados, cobriu larguras de 390, 640, 850, 1280 e 1440 px, sem estouro horizontal. As referências foram comparadas visualmente. Capturas estáticas não comprovam igualdade de todos os pixels e tempos de animação.

## Testes automatizados

- O motor passou em 111 testes. Dois ensaios dependentes de projetos específicos ficaram desativados. Entre as verificações aprovadas estão a continuidade do loop e a codificação seguida de leitura do AAC.
- O aplicativo passou em 12 testes nativos. O teste de credencial fictícia recebeu o erro 1312 no ambiente restrito e passou ao repetir a suíte na sessão do Windows. Sete testes opcionais com modelos externos ficaram desativados.
- O servidor MCP passou nos quatro testes automatizados. A soma dos testes aprovados de motor, aplicativo, servidor e interface chegou a 135, contando cada caso uma vez.
- Os oito testes do multitrack passaram com Node 24. Para repeti-los a partir da pasta de código, execute `node --test ui/tests/multitrack.test.mjs`.
- TypeScript, Vite e Cargo concluíram a compilação de produção. Restam dois avisos de compilação na dependência de áudio cpal e o aviso do Vite sobre o módulo de cena 3D carregado sob demanda, com 531 kB antes da compressão.

O teste cobriu a criação de projetos de dez horas e a renderização de amostras. Não houve audição ou exportação integral de dez horas, requisição de teste a modelos externos ou instalação sobre o sistema em uso.

## Verificação dos pacotes

O 7-Zip testou a integridade dos dois pacotes. Os seis valores de [SHA-256](../SHA256.txt) foram recalculados. O executável portátil é idêntico ao testado. O Windows informou a versão 2.10.0 para programa e instalador. O MCP respondeu à inicialização com a mesma versão. Os ícones extraídos do programa e do instalador mostram a marca azul do Bruma.

| Pacote | Tamanho em bytes |
| --- | ---: |
| [Instalador](../1%20-%20Instalador/Bruma-Studio-v2.10.0-x64.exe) | 36.402.951 |
| [ZIP portátil](../Bruma-Studio-v2.10.0-portatil.zip) | 66.075.860 |

## Capturas do aplicativo

[Início](Capturas%202.10.0/inicio.png) · [Novo projeto](Capturas%202.10.0/novo.png) · [Cena de barraca](Capturas%202.10.0/barraca.png) · [Diretor de som](Capturas%202.10.0/diretor.png) · [Progresso detalhado](Capturas%202.10.0/etapas.png) · [Crossfades](Capturas%202.10.0/crossfades.png)

[Multitrack](Capturas%202.10.0/editor.png) · [Seleção de clipe](Capturas%202.10.0/selecao.png) · [Mixer](Capturas%202.10.0/mixer.png) · [Inspetor](Capturas%202.10.0/inspecao.png) · [Variação](Capturas%202.10.0/variacao.png)

---

# Bruma Studio v2.9.0 · Camadas, extensão e variações

12 de dezembro de 2026 · Windows x64 · 551 gravações indexadas. Testes em cópias isoladas. Os projetos instalados não foram alterados.

## Camada de chuva na sessão de 10 horas

No executável, usei **+ Nova** com “chuva forte” e o pedido para começar no início, enfraquecer no meio e voltar forte até 5 horas. A gravação veio da categoria chuva forte. A timeline salvou um clipe de 0 a 18.000 segundos e três pontos de automação em 0, 9.000 e 18.000 segundos.

No menu de contexto, somei 5 e depois 30 minutos. Os novos finais foram 5h05 e 5h35. Em seguida defini 06:00:00. O ganho da faixa permaneceu em −6 dB. O motor reabriu a edição do disco e renderizou janelas de quatro segundos da camada isolada, antes do limitador. Níveis RMS em dBFS, com média da potência dos dois canais.

| Início da amostra | Com curva | Sem curva |
|---|---:|---:|
| 00:01:00 | −36,923 | −36,922 |
| 02:29:58 | −44,871 | −36,871 |
| 04:59:50 | −37,737 | −37,737 |
| 05:40:00 | −36,813 | −36,813 |
| 06:00:10 | Silêncio | Silêncio |

## Reprodução do problema na sessão de 9 horas

A faixa anterior começava às 5h e durava 0,016 s. O pedido de extensão alterava o ganho. Com o novo menu, acrescentar cinco minutos à cópia dessa faixa manteve o início e o volume. Ao criar uma nova camada com o texto original completo, o ganho voltou ao nível inicial às 5h e caiu 12 dB até 5h30 pelo pedido adicional de transição. É uma curva de ganho na própria camada.

A tentativa incompleta de variação, repetida com o plano de IA salvo, reprovou seis vezes por reuso de 100%. Após a correção, passou com 0,03% de reuso máximo. Em outro teste, pelo botão **Nova variação** com motor local, a sessão abriu com título, descrição e duração idênticos, novo identificador e nova semente. O auditor aprovou 21,34% de reuso e similaridade criativa de 0,012. O relatório indicou seis de nove camadas no momento previsto, duas com a gravação solicitada. Três eventos de trovão ficaram ausentes. O plano salvo excluía trovões. Não houve nova chamada externa à IA.

Os testes verificaram trechos, sem exportar as sessões inteiras. O recarregamento forçado do WebView no teste entre sessões gerou avisos de comunicação assíncrona. A segunda sessão abriu e as ações foram concluídas.

## Distribuição

O instalador e o ZIP passaram na verificação do 7-Zip. Os seis hashes SHA-256 conferem. O executável portátil é idêntico ao testado, com ícone extraído em 32 × 32. Aplicativo e MCP indicaram 2.9.0. O instalador não foi executado.

Motor em modo release com 111 testes aprovados, nenhum erro e dois testes opcionais ignorados.

# Bruma Studio v2.8.0 · Limpeza automática ao cancelar

12 de dezembro de 2026 · Windows x64 · WebView2

[Diretor de som](Diretor-v2.8.png) · [Novo projeto depois do cancelamento](Retorno-v2.8.png)

## Teste em uma sessão de 10 horas

Com uma cópia isolada do catálogo Pond5 de 551 gravações, usei o motor local, a análise local da imagem, o preset Dormir profundo e um loop de três minutos. Modifiquei título, narrativa, nome do projeto e orientação adicional antes de gerar. Fiz três cancelamentos sucessivos na mesma janela e, sem repetir a análise, gerei novamente.

| Momento do cancelamento | Arquivos da tentativa medidos antes do clique | Retorno ao formulário | Diretórios provisórios restantes |
| --- | ---: | ---: | ---: |
| Preparo e nivelamento, 60% | 2.179.033 bytes | 140 ms | 0 |
| Calibração, 66% | 866.941.924 bytes | 244 ms | 0 |
| Conferência da mixagem, 76% | 788.584.359 bytes | 117 ms | 0 |

A soma dos tamanhos lógicos observados foi de 1.657.705.316 bytes nas três tentativas. A alocação física depende do sistema de arquivos. Os tempos incluem o clique automatizado e a saída do Diretor, uma medição por etapa.

## Conferências

- O formulário retornou com os mesmos campos, opções, dimensões e hash da imagem exibida. O arquivo original e os arquivos de áudio e forma de onda previamente presentes no cache de teste mantiveram os hashes. Gerar áudio voltou a ficar habilitado.
- Depois de cada cancelamento, a pasta de trabalho, o diretório de cache provisório e o apontador do projeto ativo desapareceram. Os três identificadores cancelados tiveram zero registros nas tabelas projects_history, creative_history, used_slices e layer_pairings.
- A quarta geração abriu o editor com 36.000 s, seis faixas, alvo de −19,5 LUFS e loop de 180 s. O projeto concluído foi o único novo registro em Recentes, manteve a capa original e gravou timeline e relatório. O cache final continha 12 arquivos de áudio e 25 mapas de forma de onda, sem arquivos .tmp.
- Em teste separado com um destino personalizado, o aplicativo removeu a pasta temporária e a junção do Windows e preservou um arquivo vizinho. Ao adicionar um arquivo desconhecido à pasta de outra tentativa, o Bruma preservou a pasta e exibiu um aviso de limpeza incompleta.
- O teste cobre a montagem, o cancelamento e a abertura no editor. Não houve exportação integral de dez horas, audição contínua ou teste com provedores externos. A limpeza não percorre pastas de versões anteriores. O rascunho do formulário permanece na sessão aberta.

## Entrega

- Compilação de produção Rust e TypeScript/Vite concluída. Ícone do executável e versão 2.8.0 do aplicativo e do MCP conferidos.
- O portátil e o executável testado têm o mesmo SHA-256. Os seis hashes da entrega conferem. ZIP e instalador passaram no teste de integridade do 7-Zip. O instalador não foi executado.
- Testes automatizados do motor em modo release com 109 aprovações, nenhuma falha e dois testes ignorados por configuração. Incluem proteção de conteúdo alheio, isolamento do cache, preservação de outro projeto ativo e os seis presets.

# Bruma Studio v2.7.0 · Cancelamento no Diretor de som

12 de dezembro de 2026 · Windows x64 · WebView2

[Botão no Diretor](Cancelar-v2.7.png) · [Retorno a Novo projeto](Retorno-v2.7.png)

## Teste no aplicativo

Usei uma cópia isolada do catálogo real com 551 gravações Pond5, o motor interno e a análise local da imagem. O formulário tinha imagem, título e narrativa editados, nome de projeto próprio, dez horas, Dormir profundo, indicação de vento suave e loop de três minutos. A comparação automática verificou o hash da imagem exibida, suas dimensões, o texto dos campos, as seleções, o preset e a pasta de destino. O botão Gerar áudio voltou a ficar habilitado a cada cancelamento.

| Etapa exibida | Do comando de clique até a saída do Diretor | Campos preservados |
| --- | ---: | --- |
| Preparação e nivelamento, 60% | 122 ms | Sim |
| Calibração, 66% | 49 ms | Sim |
| Conferência da mixagem, 76% | 117 ms | Sim |

Uma medição por etapa no executável final, incluindo automação do clique e espera pela remoção da tela. A duração depende do dispositivo, do estado do cache e de operações de disco já iniciadas. Em uma compilação intermediária, a primeira tentativa de cancelamento durante a preparação levou 1.861 ms. Foram acrescentadas verificações de parada durante análise, reamostragem e cache.

O teste conferiu que cada operação parou, que o registro do motor não recebeu novas mensagens após o retorno e que o projeto deixou de ser o ativo. Nenhuma das três tentativas gerou timeline ou relatório, nem entradas nas tabelas projects_history, creative_history, used_slices ou layer_pairings. As pastas de trabalho canceladas preservam a cópia da cena e o diagnóstico em disco e não aparecem nos recentes.

## Funcionamento e limites

O pedido de cancelamento identifica o projeto e aguarda o término dos trabalhadores antes de devolver o formulário. A gravação final da timeline e do histórico e o cancelamento disputam o mesmo marcador de estado. Quando a gravação já começou, o programa preserva o resultado e abre o editor. A opção não cancela a fila de exportação. O formulário permanece na sessão aberta, sem garantia de recuperação após fechar o aplicativo.

O teste abrange composição e abertura da timeline. Não inclui exportação de dez horas, reprodução integral ou execução de assistentes externos. A inicialização do MCP retornou versão 2.7.0. Um serviço externo pode continuar trabalho remoto já enviado.

## Verificação da entrega

- TypeScript, Vite e build de produção Rust concluídos. Avisos de tamanho de bundle e do compilador Rust.
- Ícone extraído e versão 2.7.0 conferida. O executável do teste e o portátil têm o mesmo SHA-256.
- ZIP e instalador passaram no teste de integridade do 7-Zip. Os seis hashes de SHA256.txt foram conferidos. O instalador não foi executado.
- Testes do motor em modo release com 106 aprovados, zero falhas e dois ignorados por configuração. Incluem a disputa entre salvar e cancelar, o isolamento entre operações e os seis presets.
- A quarta geração, sem repetir a análise da imagem, abriu no editor com 36.000 segundos, seis faixas, alvo de −19,5 LUFS e loop de 180 segundos. Foi a única entrada nova nos recentes e no histórico do teste.

# Bruma Studio v2.6.0 · Diretor de som

12 de dezembro de 2026 · Windows x64 · WebView2

[Progresso](Diretor-v2.6.png) · [Etapas em 1280 × 720](Etapas-v2.6.png) · [Tema claro](Claro-v2.6.png) · [Falha controlada](Falha-v2.6.png)

## Composição e recuperação

- O executável final montou um projeto de 36.000 segundos com Dormir profundo, sete faixas e alvo de −19,5 LUFS. O motor interno selecionou sons de uma cópia isolada do catálogo Pond5 com 551 gravações. O teste cobre montagem e entrada no editor, sem exportação ou audição contínua de dez horas. Provedores externos e sessão manual MCP não foram exercitados.
- A primeira execução revelou uma resposta atrasada de 94% após 100%. A tela passou a preservar a sessão confirmada. No teste final houve uma única conclusão. A barra divide o maior percentual confirmado em oito partes. Enquanto o motor prepara o cache e nivela, ela permanece em 60% até novo evento.
- O Log preserva as mensagens mesmo quando várias etapas terminam juntas. Os tempos da lista usam os horários das mensagens, com precisão de segundos. A onda representa atividade. A tela lê os indicadores do relatório, da timeline ou das mensagens do motor. Na última composição, o reuso informado foi 0% e a distância criativa 0,47.
- Conferidos temas escuro e claro, movimento e transparência reduzidos, janelas de 1280 × 720, 850 × 650 e 1440 × 900. Com painel aberto em 1280 × 720 a área externa mediu 1280 × 720. Escape manteve o Diretor aberto. O teste de hover confirmou a dica do primeiro segmento.
- Em teste separado com raiz incompatível, o Diretor exibiu a falha em 76% e retornou ao formulário com o título preenchido. A composição não expõe cancelamento nativo. Sem controles de demonstração nem som de conclusão. O editor abre pelo fluxo existente e a animação de saída termina sobre ele.

## Desempenho observado

- Nas duas amostras de 3,2 segundos da compilação final, o intervalo entre chamadas de requestAnimationFrame no percentil 99 foi de 4,3 ms. Máximo de 4,4 ms. Em uma execução anterior houve um intervalo de 24,9 ms. A cadência das chamadas WebView2 não garante a taxa física de apresentação nem a ausência de travamentos em outros computadores.
- Em 650 ms com painel aberto foram medidos 40 desenhos da chuva e 120 traços da onda em três camadas, cerca de 61 ciclos por segundo. Recolhido, 20 desenhos da chuva e zero da onda. Com movimento reduzido e depois de entrar no editor, zero em ambos. Nenhum elemento do Diretor permaneceu no editor.

## Histórico e verificação

- 33e7675 atualiza versões, manifestos, instalador, guias e identificação do editor.
- 0223f8c liga App.tsx, RainDirector.tsx, DirectorStage.tsx e DirectorCanvas.tsx aos eventos existentes.
- f9c09cd implementa o estilo do cartão em liquid/load.css.
- d1901e8 estabiliza a conclusão e ajusta telemetria, desenho e dimensões do painel.
- 85f3526 distingue avisos de medição e falhas no histórico.
- Código de áudio, comandos nativos, IPC e stores sem alterações. Build com npm.cmd --prefix ui run build (tsc -b e Vite) e cargo build --release --offline --workspace. Não existe script de lint na interface. Houve avisos de tamanho de bundle e avisos do Rust.
- Conferidos versão 2.6.0, ícone do executável, inicialização do MCP 2.6.0, integridade do ZIP e instalador pelo 7-Zip e seis hashes SHA-256. O executável portátil tem o mesmo hash da cópia de teste. O instalador não foi executado.
- Para consultar a base no PowerShell com a árvore limpa, execute git -C "<pasta das versões>\Bruma Studio v2.6.0" switch -c restaurar-v2.5 base-v2.5.0. Isso troca os fontes. O executável anterior continua na pasta da v2.5.0.

# Bruma Studio v2.5.0 · Novo projeto

12 de dezembro de 2026. Executável portátil Windows x64 em WebView2. Acervo isolado de 14 gravações em 7 categorias. [Visual em duas colunas](Novo-projeto-v2.5.png) · [Janela compacta](Compacto-v2.5.png) · [Menu de loop](Loop-v2.5.png).

## Presets e composição

Cada linha corresponde a uma composição real aberta no editor. A coluna de volume mostra o alvo salvo na EDL após ajuste pela intensidade. O valor mostrado no seletor é a referência do preset em intensidade equilibrada. O teste verificou a criação da timeline, sem renderização dos arquivos finais.

| Sensação | Duração | Alvo na EDL | Faixas |
| --- | ---: | ---: | ---: |
| Dormir profundo | 15 min | −19,5 LUFS | 6 |
| Relaxar | 1 min | −18,0 LUFS | 5 |
| Acalmar | 15 min | −19,9 LUFS | 5 |
| Foco e estudo | 15 min | −16,5 LUFS | 5 |
| Meditar | 15 min | −19,6 LUFS | 4 |
| Tempestade | 15 min | −14,4 LUFS | 6 |

O teste com Dormir profundo foi executado na primeira compilação desta versão. Os demais usaram a compilação final. No histórico compartilhado do pequeno acervo, o controle de originalidade rejeitou composições com 50% de reutilização contra o limite de 25%. Acalmar, Foco e estudo e Meditar foram validados separadamente em pastas novas, sem modificar o limite. Uma recarga forçada da WebView durante o ensaio provocou avisos de IPC. Os testes separados usaram novas instâncias.

## Interface

- Áreas de visualização de 1650 × 880, 1280 × 720, 850 × 650, 620 × 660 e 390 × 700. Contêiner principal sem transbordamento horizontal. Em 1024 × 510 o menu de loop abriu acima do botão. A seleção por teclado aplicou a opção de 3 minutos.
- Seis perfis selecionados via clique, navegação com setas, busca por categoria, reindexação, gaveta de prioridades, abertura dos dois menus de IA e Escape. Testes de tema escuro e claro com transparência reduzida, envio de imagens clara e escura pelo evento de soltar arquivo e análise local manual.
- Após a análise local, a troca para cinco horas preservou o título e a sensação Tempestade. A composição foi gerada com 0 h e 15 min. O editor abriu sem elementos da paisagem ou do carregamento.
- Em 1280 × 720 durante 3,2 s de digitação, o WebView2 registrou aproximadamente 240 chamadas de requestAnimationFrame por segundo, maior intervalo de 4,3 ms. A Início ficou com zero animações ativas atrás do modal. Essa amostragem mede a cadência dos callbacks, sem medir a apresentação física da tela.
- Permaneceram fora do teste os serviços externos de IA, a gravação na área de transferência e o seletor de pastas do Windows. O aplicativo continua usando os serviços nativos. A busca de categorias não altera as prioridades.

## Alterações e recuperação

- 5915813 atualiza metadados da versão. fd0e878 ajusta os menus em Primitives.tsx.
- 1cb033f reorganiza Creator.tsx, NewProjectDialog.tsx, RainDirector.tsx e create.css. ca09c1a integra a busca em StudioLibrary.tsx e o layout da coluna direita.
- cb7769b ajusta as duas colunas, a navegação por teclado e a inicialização da busca em NewProjectDialog.tsx, StudioLibrary.tsx e create.css.
- A auditoria do código não encontrou alterações no motor Rust, geração, IPC, MCP e editor de áudio, exceto pelo indicador de versão no editor. Os estilos usam os tokens da Início, a paisagem em cache e os componentes Choice e Fold. As simulações de áudio e o botão de demonstração foram omitidos.

Para consultar a versão anterior em uma nova branch, use o PowerShell com a pasta correta. A pasta original v2.4.0 permanece disponível.

    git -C "<pasta das versões>/Bruma Studio v2.5.0" switch -c restaurar-v2.4 base-v2.4.0

---

# Bruma Studio v2.4.0 · blocos de saída do miniplayer

12 de dezembro de 2026 · Windows x64 · cópia isolada do projeto real da caverna de 10 h, 9 faixas e 48 kHz. Em cada dispositivo, 25 retomadas perto de 1 h e 25 perto de 9 h. A primeira abertura a frio e a reprodução integral das 10 h ficam fora da medição. [Dados das 300 ações](Miniplayer-v2.4.0.csv).

## Pausa e retomada

Tempos em milissegundos. Botão mede do clique ao estado ocupado no DOM. Conclusão mede do clique à liberação do botão. Motor mede da solicitação nativa até o primeiro bloco com dados no callback de saída. Esses intervalos se sobrepõem. P95 e máximo referem-se ao motor. Faltas são quadros ausentes na fila interna do Bruma.

| Saída | Bloco | Botão médio | Conclusão média | Motor médio | P95 | Máximo | Faltas |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Logitech G733 | 10,000 | 0,406 | 4,050 | 5,783 | 9,955 | 9,974 | 0 |
| Sonar Gaming | 3,000 | 0,470 | 4,320 | 1,589 | 2,991 | 3,220 | 0 |
| Sonar Chat | 3,000 | 0,426 | 4,446 | 1,934 | 5,979 | 7,022 | 0 |

O contador parou nas pausas e avançou com sinal nos dois canais em todas as retomadas. Ao minimizar, a animação parou e a reprodução continuou. Os testes não mediram o processamento do Sonar, o enlace sem fio nem o atraso acústico até os fones.

## Estabilidade do relógio

| Saída | Relógio em s | Áudio processado em s | Diferença em ms |
| --- | ---: | ---: | ---: |
| Logitech G733 | 9,325 | 9,320 | -5 |
| Sonar Gaming | 30,017 | 30,015 | -2 |
| Sonar Chat | 30,011 | 28,992 | -1019 |

A configuração inicial segue a saída do editor. O G733 aceita no mínimo 10 ms em modo compartilhado. Na primeira compilação, o Sonar Gaming em 2 ms consumiu 30,518 s em 30,016 s e o Sonar Chat em 2,667 ms consumiu 36,709 s em 30,017 s. Os dois períodos foram descartados. O miniplayer passou a solicitar 3 ms no Sonar. O projeto permanece em 48 kHz. A prévia do Gaming usa a conversão sinc do motor para a saída de 96 kHz. O Chat opera em 48 kHz e continuou apresentando desvio de tempo. Evite essa saída. Para prévia rápida neste PC, escolha Sonar Gaming e confira o roteamento e os efeitos no SteelSeries GG. Para conferir a mixagem, use a saída direta. Os sete testes automatizados de reprodução passaram. A exportação não foi alterada.

---

# Bruma Studio v2.3.0 · retomada do miniplayer

12 de dezembro de 2026 · Windows x64 · cópia isolada do projeto da caverna com 36.000 segundos, 9 faixas e 48 kHz. Teste por amostragem no executável portátil. Foram 25 pausas e retomadas perto de 1 h e mais 25 perto de 9 h. [Medições por clique](Miniplayer-v2.3.0.csv).

| Medição de 50 retomadas | Mínimo | Média | P95 | Máximo |
| --- | ---: | ---: | ---: | ---: |
| Clique até botão ocupado no DOM | 0,5 ms | 0,64 ms | 0,8 ms | 0,9 ms |
| Clique até botão liberado | 4,2 ms | 4,69 ms | 5,3 ms | 5,7 ms |
| Comando no motor até início do bloco com dados | 0,111 ms | 4,96 ms | 9,448 ms | 9,788 ms |

A v2.2.0 registrou 65,9 a 81,9 ms até liberar o botão em três retomadas. As medições do motor e da interface se sobrepõem e têm inícios diferentes. O dispositivo entregou blocos de 10 ms. A latência acústica e a primeira abertura a frio ficam fora dessas medições.

Em todas as pausas, a posição permaneceu igual entre duas leituras iniciadas após 45 ms. Todas as retomadas avançaram com sinal nos dois canais. O contador acumulado de falta de amostras permaneceu zerado. Cinco cliques no mesmo turno deixaram a reprodução pausada e o controle disponível. As 87 leituras durante maximização, minimização e nova maximização mostraram avanço de 14,91 s em 14,907 s, sem paradas. As sete animações pararam ao minimizar e voltaram ao maximizar.

Seis testes unitários de reprodução passaram, incluindo a rampa de ganho até a unidade e a conservação de amostras. A alteração afeta a monitoração e mantém o processamento de exportação. Não houve comparação acústica independente.

---

# Bruma Studio v2.2.0 · teste real do miniplayer

12 de dezembro de 2026 · Windows x64 · projeto da caverna, 36.000 segundos, 9 faixas, 48 kHz.

## Janela e áudio

O teste usou o executável portátil e uma cópia isolada do projeto. O identificador da janela principal foi fixado no início de cada execução e conferido com o ID do processo. As leituras da API nativa confirmaram minimização, restauração e maximização. O navegador continuou informando que a página estava visível mesmo minimizada.

- Janela maximizada em 1920 × 1080 e restaurada em 1440 × 900. A paisagem teve sete animações ativas em ambos os tamanhos.
- Nas duas minimizações, 56 e 32 leituras confirmaram zero animações em execução e relógios visuais congelados. As sete animações voltaram após maximizar ou restaurar.
- Em 43,697 s de observação, a posição do motor avançou 43,700 s. Foram 253 leituras, zero paradas, zero posições repetidas, zero quadros de áudio perdidos. A saída informou blocos de 10 ms. O sinal estéreo foi conferido por telemetria. A sessão de 10 horas foi amostrada no início, sem escuta integral.
- Na repetição com diagnóstico desconectado, a posição avançou de 2,112 para 12,292 s e a janela minimizada permaneceu com zero animações. A maximização reativou o movimento.

## Botão de reprodução

O botão usa ícones vetoriais, área de clique ampliada e bloqueio enquanto o comando está em andamento. A retomada reutiliza o volume e evita uma chamada redundante. A leitura periódica de posição não atualiza o botão durante uma troca.

Seis cliques alternados indicaram 0,7 a 1,1 ms para atualizar o estado do botão no DOM. As três pausas concluíram em 7,2 a 10 ms e as três retomadas em 65,9 a 81,9 ms até o comando terminar. Essas medidas não representam o atraso acústico até os fones. Uma sequência de cinco cliques sintéticos no mesmo turno terminou em pausa com o botão novamente disponível.

[Registro completo](real220.log) · [Amostras](real220.json) · [Segunda execução](idle220.log) · [Janela maximizada](maxReal220.png)

## Versões anteriores

# Bruma Studio v2.1.0 · validação do Início

12 de dezembro de 2026 · aplicativo Windows x64, Tauri e WebView2.

[Início](Inicio-v2.1.png) · [Miniplayer](Miniplayer-v2.1.png) · [Compacto](Compacto-v2.1.png) · [Arquivo](Arquivo-v2.1.png) · [Menu do cartão](Menu-v2.1.png) · [Ambiente](Ambiente-v2.1.png) · [Transparência reduzida](Reduzido-v2.1.png)

## Resultados

- O executável final abriu em diretório isolado com um projeto de 15 minutos, seis faixas e um acervo de 14 gravações. A validação usou áreas de visualização de 1920 × 1080, 1280 × 720 e 850 × 650, com barra lateral expandida e recolhida. Em 850 × 650 sobraram 90 px entre o cartão e o miniplayer.
- O botão Ambiente iniciou chuva forte-2.wav e o menu trocou para floresta-1.wav. As duas prévias do acervo avançaram e a primeira parou na troca. A amostra do acervo tem até 30 s e se repete. A seleção é heurística e depende dos nomes e categorias existentes. O player do projeto usa a mixagem nativa, sem esse limite de 30 s.
- Em Projetos recentes a posição nativa avançou para 0,772 s, com sinal à esquerda e à direita. A pausa interrompeu o motor. O volume foi ajustado de 55% para 54%. Após a retomada a posição chegou a 2,164 s. Foi medida a reprodução por software, sem avaliação acústica externa.
- Abrir e cancelar Novo projeto, abrir o editor durante a prévia e voltar ao Início funcionaram. No editor, a instrumentação encontrou zero elementos da paisagem ou miniplayer, zero animações da paisagem e ambos os reprodutores parados. Não houve erro de console registrado na interação final.
- Durante 3,2 s em 1920 × 1080 houve cerca de 240 chamadas de requestAnimationFrame por segundo, P99 de 4,3 ms e máximo de 4,4 ms, com sete animações ativas. A transparência reduzida resultou em zero animações ativas. A medição não representa os quadros efetivamente apresentados pela GPU nem assegura fluidez em todas as máquinas.
- O desenho estático usa cache em canvas. Chuva, névoa e luz usam transformações e opacidade. O cursor usa um único callback por quadro e para de interpolar ao atingir o alvo. A paisagem pausa fora da área visível. As animações decorativas em primeiro plano continuam usando GPU quando habilitadas.
- O teste não incluiu minimizar fisicamente a janela, um projeto sem capa, uma sessão de dez horas, alternância entre dois projetos diferentes ou medição de CPU/GPU em repouso. Recomenda-se validar esses casos no equipamento de uso.

## Código

- 8ac69c8 — versão e documentação, Desk.tsx, liquid/appearance.ts, Primitives.tsx e home.css.
- 0c2777c — Start.tsx, liquid/Listen.tsx e liquid/listen.css. Integração com APIs existentes. O protótipo não fornece áudio de produção. Usamos gravações reais e mantivemos os controles da janela do Windows.
- Revisão final — dimensionamento e pausa da paisagem, troca de gravação, capturas e documentação.

TypeScript e Vite passaram pelo comando npm.cmd --prefix ui run build. A compilação cargo build --release --offline --workspace terminou com avisos. O Vite aponta o tamanho do módulo studioWorkScene. O pacote não define lint ou teste de frontend. As verificações do motor abaixo são históricas da v2.0.0.

A comparação com base-v2.0.0 mantém intactos engine, mcp-bridge, src-tauri/src, ui/src/ipc, ui/src/stores, config, vendor, scripts e prompts. O Início usa os serviços existentes. Abrir uma prévia de projeto seleciona a sessão no motor. A restauração da anterior depende de ela ainda estar disponível. A v2.0.0 permanece em pasta separada.

## Histórico

# Validação do Bruma Studio v2.0.0

Windows x64 · WebView2 · 12 de dezembro de 2026

## Aplicativo

O teste abriu o executável de produção com diretórios BRUMA_DATA_DIR separados das bibliotecas de trabalho. Usou um acervo de teste de 14 gravações, sem chamadas a serviços de IA externos. A interface recebeu a imagem pelo evento de arraste do Tauri. Foi testada a análise local manual, com título e nome do projeto sincronizados, 0 h e 15 min. Com histórico novo, o editor abriu automaticamente com seis faixas e duração de 900 s no projeto e na EDL. Nenhuma camada de paisagem ou tela de criação permaneceu montada no editor.

No acervo com histórico repetido, o motor recusou 60% de reuso após seis tentativas, com limite de 25%. A interface preservou os campos e exibiu o alerta em [Novo projeto](Reuso-v2.png). O motor decide se a composição é válida.

| Tela | Escuro | Claro | Transparência reduzida |
| --- | --- | --- | --- |
| Início | [Ver](Inicio-v2.png) | [Ver](Inicio-claro-v2.png) | [Ver](Inicio-reduzido-v2.png) |
| Novo projeto | [Ver](Novo-v2.png) | [Ver](Novo-claro-v2.png) | [Ver](Novo-reduzido-v2.png) |
| Diretor de som | [Ver](Diretor-v2.png) | [Ver](Diretor-claro-v2.png) | [Ver](Diretor-reduzido-v2.png) |

Também foram verificados busca de projetos e categorias, [Fila](Fila-v2.png), [Aparência](Aparencia-v2.png), [Prioridades](Prioridades-v2.png), [seletor de imagem](Selecao-IA-v2.png), setas, Esc, Cancelar e [prévia após análise](Cena-v2.png). Janela de 1440 × 900 com emulação adicional de 1000 × 680 e 1900 × 1020. Na tela protegida de geração, o teste aplicou os estados visuais de tema diretamente ao documento para não interromper a tarefa. Nenhum alerta ou erro de console observado na interação final.

## Cadência

Amostras de 3,2 segundos com requestAnimationFrame no WebView2, modo escuro e animações habilitadas. P99 indica o intervalo abaixo do qual ficaram 99% das amostras.

| Tela | Chamadas por segundo | P99 | Máximo |
| --- | ---: | ---: | ---: |
| Início | 240 | 4,3 ms | 4,4 ms |
| Composição com histórico expandido | 240 | 4,3 ms | 4,3 ms |

Ambas as amostras ficaram abaixo do orçamento de 16,67 ms por quadro a 60 Hz. O teste mede agendamento no navegador. Ele não comprova apresentação física pela GPU, latência de áudio, ausência de quedas durante toda a sessão ou desempenho em outros computadores. Uma compilação intermediária apresentou um intervalo de 33,7 ms enquanto havia outras tarefas de compilação. Para uma sessão longa, confira o contador de quadros do WebView2 com a carga real de trabalho.

## Implementação

- d5b5455 — base local da versão 1.11.0, prévia à alteração.
- a2e7537 — theme.ts, Glass.tsx, liquid/appearance.ts, system.css, versão no Desk e metadados do pacote.
- 912496f — liquid/Primitives.tsx, primitives.css e landscape.ts. Paisagem desenhada fora da tela por tamanho, chuva e névoa por transformações CSS, reflexos por demanda, menus em portal.
- 0d24f10 — Start.tsx e liquid/home.css. Projetos do usuário, filtros e estilos do shell.
- 038a596 — Creator.tsx, NewProjectDialog.tsx, RainDirector.tsx, RainPriorities.tsx, StudioLibrary.tsx e liquid/create.css.
- 14b46dc — DirectorStage.tsx e liquid/load.css. Progresso proporcional, relógio independente, gaveta com mensagens nativas e rolagem condicional.
- Revisão final — correções de contraste, espaçamento, comportamento com transparência reduzida, cartões memorizados, avisos de validação, Ajustes, Fila, documentação e capturas.

Não foram incluídos o player simulado, botões de demonstração, controles falsos de janela, telemetria inventada ou cancelamento sem suporte. A análise depende do botão existente. A conclusão abre o editor sem atraso intencional. Em caso de falha a mensagem retorna ao formulário. A barra mantém os oito segmentos proporcionais da versão anterior. A chuva decorativa é uma textura SVG movimentada via CSS.

## Verificações técnicas

- npm.cmd --prefix ui run build executou tsc -b e Vite. O pacote studioWorkScene de 531 kB gerou aviso de tamanho. Não há scripts UI dedicados de lint e teste.
- cargo build --release --offline --workspace concluiu com avisos de compilação. cargo test --offline --release -p audion-engine --lib concluiu com 101 aprovações, zero falhas e dois testes ignorados pelo projeto que dependem de um projeto real.
- A comparação com base-v1.11.0 não encontrou alterações em engine, mcp-bridge, src-tauri/src, vendor, prompts, config, scripts, ui/src/ipc ou ui/src/stores. A versão mudou nos metadados.
- Para consultar a base sem apagar a v2, na raiz do repositório local, com a árvore limpa, execute `git switch -c restaurar-v1.11 base-v1.11.0`. Para voltar, use `git switch ui/liquid-glass-core`. Isso alterna o código. Os pacotes de distribuição são independentes do Git.

Os seis hashes em SHA256.txt conferem. O 7-Zip verificou o instalador e o ZIP portátil. O executável possui ícone e informa versão 2.0.0. O MCP respondeu ao pedido initialize com a mesma versão. Não foi feita instalação sobre uma versão anterior.

## Histórico de validação anterior

# Validação do Bruma Studio v1.11.0

Windows x64 · 12 de dezembro de 2026

## Teste da agulha

Sessão real de 36.000 s com nove faixas em cópia isolada. Executável release, WebView2, janela de 1855 × 843 pixels CSS. A monitoração do Bruma foi silenciada durante a medição. O volume do Windows não foi alterado.

Para cada dispositivo, fizemos 30 arrastes de 1 h para 9 h, 30 para destinos diferentes e mais seis varreduras de 80 movimentos cada. As medianas incluem a primeira busca. O contador de falta de amostras é acumulado desde o início da reprodução e inclui as varreduras.

| Saída | Bloco (ms) | Série | Cache | Fila mediana (ms) | Callback mediana (ms) | P95 (ms) | Máximo (ms) | Amostras em falta no ensaio |
|---|---:|---|---:|---:|---:|---:|---:|---:|
| Sonar Gaming compartilhado | 2,000 | 1 h a 9 h | 29/30 | 0,283 | 1,348 | 2,458 | 2,806 | 0 |
| Sonar Gaming compartilhado | 2,000 | Variada | 0/30 | 2,446 | 3,299 | 4,611 | 6,835 | 0 |
| G733 compartilhado | 10,000 | 1 h a 9 h | 29/30 | 0,297 | 5,788 | 10,769 | 10,840 | 0 |
| G733 compartilhado | 10,000 | Variada | 0/30 | 2,087 | 7,617 | 11,557 | 12,058 | 0 |
| G733 exclusivo | 3,000 | 1 h a 9 h | 29/30 | 0,317 | 4,872 | 8,647 | 8,792 | 0 |
| G733 exclusivo | 3,000 | Variada | 0/30 | 2,287 | 7,144 | 9,941 | 10,312 | 0 |

O tempo da fila vai do aceite do comando nativo à publicação do novo trecho. O tempo do callback vai do mesmo aceite até a leitura do primeiro quadro pelo callback. Os tempos se sobrepõem. O bloco corresponde à quantidade de quadros por chamada dividida pela taxa de amostragem. O processamento do Sonar, a transmissão sem fio, a entrega do mouse ao aplicativo e o tempo acústico até o ouvinte ficam fora da medida. Nenhum dos ensaios reproduziu dez horas contínuas.

O preset mais agressivo de reserva registrou falta de amostras e foi descartado. A compilação entregue mantém uma reserva maior e não muda a resolução de exportação. O modo exclusivo usa PCM de 16 bits somente para monitoração.

## Comparação de áudio

Foram renderizadas prévias WAV de cinco segundos em três posições pelo mesmo comando nativo nas versões 1.10.0 e 1.11.0. A comparação abaixo usa os bytes PCM de 48 kHz, 16 bits e dois canais. Não é uma medição da saída física ou de uma exportação integral.

| Posição | SHA-256 dos dados PCM idênticos nas duas versões |
|---|---|
| 1 h | 84285647c8a9e556edd933decd3ef2b731fd9a23482b38ef29eaf3289a364510 |
| 5 h | e48cbf8a654296ee7c1ec4e4ddbc2a5bc2c81813de5d9aca9fbddb02d2ff38b3 |
| 9 h | 6154d69ad9e33dfc215f955b682da04dd11e30cfcd0c61ea4a7eb765ccffa5f0 |
