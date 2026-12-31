# Bruma Studio v3.24.0

## Atalhos do editor

| Tecla | O que faz |
|---|---|
| Espaço | Tocar ou pausar |
| ← / → | Voltar ou avançar 10 segundos |
| Shift + ← / → | Voltar ou avançar 1 minuto |
| Home | Voltar ao início |
| Alt + ← / → | Mover o clipe selecionado em 1 segundo |
| Ctrl+1, 2, 3, 4 | Abrir Diretor, Manual (Inspetor), Relatório ou Equipe |
| Ctrl+K, Ctrl+D | Dividir ou duplicar o clipe |
| Ctrl+Z, Ctrl+Y | Desfazer ou refazer |
| J, K, L | Voltar tocando, pausar, avançar tocando (repita: 2× e 4×) |
| Ctrl+L, Shift+Espaço | Repetir a seleção ou tocar a partir dela |
| Del, Shift+Del | Apagar, ou apagar e puxar o que vem depois |
| T, S | Trocar Mover/Tempo, ligar o encaixe |
| M, Ctrl+[ e Ctrl+] | Criar marcador, ir ao anterior ou ao próximo |
| Ctrl+A, Ctrl+Shift+A | Selecionar todos os clipes ou nenhum |
| F1 | Ver e trocar todos os atalhos |
| Ctrl+E, Ctrl+, | Abrir Exportar ou Ajustes |

Enquanto você digita em um campo, as setas, Home e Ctrl+número não mexem no editor.

## Respiração orgânica, diagnóstico e modelo do canal

O botão ≈ de cada faixa liga a respiração orgânica: o volume deriva devagar, até 1,5 dB para mais ou para menos, em ciclos de 6 a 18 minutos. A onda aparece sobre os clipes. A linha amarela é o volume; a tracejada, a distância.

Clique em um clipe da timeline, ou no nome de uma gravação do acervo, para ver volume, chiado, estalos, o trecho limpo mais longo e em quantos vídeos publicados do canal ela já tocou.

Em Inteligência > Canais, o Modelo de som guarda EQ e reverb da chuva principal, cama de ruído, modo fone e sensações preferidas. Ele vale para os próximos vídeos do canal.

## Bruma Encoder

Em Exportar, selecione os formatos e clique em Enviar ao Encoder. Para gerar só MP3, escolha MP3 + AAC e desligue AAC. O Bruma Encoder abre em uma janela própria. Acompanhe o tempo estimado, cancele tarefas ou abra a pasta do resultado. O botão Fila no Studio traz a janela de volta.

Assim que a tarefa aparecer na fila, você pode editar outro projeto ou fechar o Studio. A fila guarda a mixagem do momento do envio. Mantenha o computador ligado e os arquivos de origem disponíveis. Com tarefas ativas, fechar a janela do Encoder a minimiza. Se o processo for interrompido à força, reenvie a tarefa interrompida. As tarefas que estavam aguardando continuam na fila ao abrir o Encoder.

Os projetos são exportados um de cada vez. Dentro de cada projeto, o motor processa faixas em paralelo e preserva a ordem da soma. A verificação final mede o arquivo entregue. A exportação de sessão do Audition e a renderização do módulo Chuva continuam nos fluxos próprios do Studio.

## Ganho da faixa

Arraste a barra à esquerda do valor em dB ou clique no número, digite por exemplo +8,5 e pressione Enter. Esc cancela a digitação. As setas do controle deslizante ajustam 0,1 dB por vez. A timeline e o mixer aceitam de −48 a +12 dB. Durante a reprodução, o ajuste é ouvido ao arrastar. Soltar o controle grava uma alteração no histórico.

Para ouvir a faixa sozinha, use S. Se estiver silenciosa, confira M e se outra faixa está em solo. A meta de LUFS da exportação ainda controla o volume geral da mixagem.

## Início · v2.14.0

Em Ajustes, escolha o tema, a atmosfera e o nome exibido na saudação. Use Todos os ajustes para dispositivos, modelos e armazenamento. No Acervo, pesquise categorias e ordene por quantidade ou nome.

## Carregamento e controles da v2.13.0

O Diretor de som usa o cartão e as animações do modelo Liquid Glass enviado. Ver progresso abre a lista de etapas e o log. Para interromper a montagem, clique em Cancelar e confirme em Cancelar geração. Continuar fecha a confirmação.

A barra desliza até o último percentual informado pelo motor e aguarda a próxima atualização. Os 100% dependem da conclusão do trabalho. O relógio mostra o tempo real.

Ao concluir, a timeline abre automaticamente em cerca de dois segundos. Para manter o cartão aberto, interaja com as ações no rodapé após a conclusão. Escape ou Abrir no editor levam à timeline. Ouvir prévia usa o áudio do projeto. Refazer gera uma variação em outra sessão e preserva a anterior. Abrir no editor mostra a sessão. Em Aparência, ative a opção de seguir a transparência reduzida do Windows se preferir. As opções de movimento reduzido continuam disponíveis.

A janela do Windows passa a fornecer os dois tamanhos de ícone. O ganho e o panorama das faixas têm os controles centralizados.

## Da cena ao multitrack

1. No Início, ouça os projetos recentes ou abra Projetos. Você pode buscar por título ou narrativa e filtrar pela sensação.
2. Em Novo projeto, use **Testar cena** para experimentar uma cabana, uma floresta ou uma barraca. Edite a descrição, escolha a sensação e ajuste a duração. A troca de exemplo pede confirmação quando já existe uma cena.
3. Solte uma imagem com os dois campos de texto vazios para usar a **Análise automática**. O motor local começa com essa opção ligada. Para cada modelo externo, marque a opção se quiser enviar a imagem automaticamente ao provedor. Se já escreveu o título ou a narrativa, use a análise manual quando desejar.
4. Durante a montagem, abra **Ver progresso** para acompanhar as etapas. Ao gerar uma variação, o Diretor cria uma nova sessão a partir da proposta sonora. Para manter edições manuais, volte à sessão de origem.
5. No editor, selecione um clipe e clique na duração para enquadrá-lo. Posicione o cursor no trecho audível e pressione **Ctrl+K** para cortar. A parte à direita fica selecionada. Use **Alt+←** ou **Alt+→** para mover um segundo. Segure **Shift** junto para mover um décimo de segundo. **Esc** limpa a seleção e **Ctrl+Z** desfaz a última edição.
6. Arraste uma caixa em volta de vários clipes. Use **Ctrl+C** e **Ctrl+V** para copiar e colar preservando o intervalo entre as faixas. Confira as transições em **Ouvir emenda**.

## Camadas e variações

- **+ Nova** abre o formulário de camada. Experimente o nome “Chuva forte” com “Do início até 5 horas, mais fraca no meio e depois mais forte”. O ponto mais baixo fica em 2h30, com redução de 8 dB na camada. A intensidade retorna ao valor inicial às 5h. Se acrescentar “depois ficar baixa com 30 minutos de crossfade”, o Bruma reduz o ganho dessa camada por mais 30 minutos. Essa transição atua sobre a camada, sem criar outra faixa.
- **Botão direito → Estender** permite somar minutos ou definir o horário final, por exemplo, `06:00:00`. Confira o novo fim e clique em **Estender camada**. O último clipe é o que termina mais tarde na faixa. Para ultrapassar o fim do projeto, aumente primeiro a duração da sessão.
- **Nova variação** cria outra sessão com o mesmo título, a mesma narrativa e outra semente. O Diretor procura alternativas para as gravações livres desde a primeira tentativa. As obrigatórias e as janelas de origem explícitas são preservadas. Acervos sem alternativas suficientes ainda podem exigir outros arquivos.
- Para refazer uma camada curta criada na versão anterior, crie a nova, confira o resultado e remova a antiga pelo menu de contexto. O Bruma preserva as edições já salvas.

## Diretor de som

Para interromper a montagem, clique em **Cancelar** no Diretor de som e confirme em **Cancelar geração**. Aguarde a mensagem **Cancelando criação…** desaparecer. O Bruma volta a **Novo projeto** com a imagem, o título, a narrativa e os ajustes da mesma sessão. Você pode editar os campos e clicar em **Gerar áudio** novamente. A nova geração começa do início.

O cancelamento fica disponível até o início da gravação final da timeline e do histórico. Depois desse ponto, o Bruma conclui a gravação e exibe o resultado. A espera para parar depende da leitura de disco e da operação em andamento. As tentativas canceladas ficam fora de Projetos recentes. A preservação do formulário vale enquanto o app permanece aberto.

Ao cancelar, o Bruma espera o motor parar e apaga os arquivos de trabalho da tentativa, incluindo a cópia da capa, o registro de montagem e os novos arquivos de áudio e formas de onda ainda provisórios. A imagem original, as gravações e o cache anterior são preservados. Se houver conteúdo desconhecido na pasta do projeto, ela é preservada e aparece um aviso. A limpeza vale para cancelamentos nesta versão, sem varrer pastas de versões anteriores.

Ao escolher **Gerar áudio**, o Diretor de som mostra a operação em curso e o tempo decorrido. A barra conserva o maior percentual informado durante a composição. Ela pode permanecer parada enquanto o motor prepara gravações ou mede o volume. A etapa e o registro acompanham também novas tentativas.

Em **Ver progresso**, alterne entre **Etapas** e **Log**. Os indicadores mostram reuso de trechos, distância criativa e volume alvo conforme os dados chegam. O alvo em LUFS orienta a mixagem. O volume integrado do arquivo completo só é conhecido depois da exportação.

Quando a timeline e o relatório estiverem prontos, o editor abre automaticamente. Em caso de erro, consulte o registro e escolha **Voltar ao projeto**. Durante a composição, Escape e cliques fora do cartão não fecham a tela.

## Novo projeto e sensações

Escolha um perfil antes de analisar a imagem para orientar a narrativa. No computador, os seis presets ficam abaixo do compositor. Em janelas de até 820 px de largura, aparecem no topo. Use as setas para mudar de sensação. A descrição indica como o som evolui. O alvo base é a referência em intensidade equilibrada. O motor ajusta esse valor conforme a intensidade da cena.

Você pode escrever o título e a narrativa sem carregar uma imagem. Use **Prioridades** para escolher gravações ou pastas de preferência. A busca no acervo filtra somente a lista. Para gerar 15 minutos, indique 0 h e 15 min. O botão **Gerar áudio** permanece no rodapé.

## Escolher a saída do miniplayer

Abra Ajustes → Saída de áudio → Saída do miniplayer. A lista mostra primeiro as saídas com menor bloco compartilhado previsto. Para o SteelSeries Sonar, o miniplayer solicita pelo menos 3 ms para evitar que o relógio da prévia avance rápido demais. Esse tempo exclui a transmissão sem fio, o processamento de dispositivos virtuais e o tempo até os fones. A configuração inicial acompanha a saída do editor. Neste PC, use Sonar Gaming para a prévia rápida. Evite o Sonar Chat, que apresentou desvio de tempo mesmo com blocos de 3 ms.

Para testar outro dispositivo, escolha o nome e reabra a prévia de um projeto recente. Um dispositivo escolhido aqui usa WASAPI compartilhado, mesmo quando o editor usa saída exclusiva. Se estiver desconectado, o Bruma tenta a saída padrão do Windows. Se escolher o Sonar, confira o destino do áudio no SteelSeries GG. Para conferir a mixagem, prefira a saída direta dos fones. A opção não modifica a exportação, a reprodução de Ambiente ou o padrão do Windows.

## Retomada do miniplayer

Ao pausar um projeto recente, o Bruma conserva a sessão de áudio e a fila de amostras. Reproduzir retoma do ponto pausado. Fechar o miniplayer libera a saída. A transição dura cerca de 1 ms para suavizar o corte. A primeira abertura do projeto ainda exige preparar a mixagem.

## Minimizar durante a reprodução

O Início acompanha o estado da janela do Windows. Minimizar pausa as animações de chuva, luz, névoa e fundo. Restaurar ou maximizar a janela libera as animações novamente, respeitando as preferências de aparência. Perder o foco para outro programa não equivale a minimizar. Os controles de pausa e volume do miniplayer continuam independentes do estado da janela.

## Ouvir na página inicial

- **Ambiente** toca uma amostra de até 30 segundos em repetição. Use os três pontos ao lado para trocar a paisagem e a gravação. O Bruma procura por palavras no nome e na categoria do acervo. Se não houver correspondência, escolhe outra gravação disponível. O nome aparece no miniplayer.
- **Projetos recentes** permite ouvir a mixagem pelo botão triangular. O miniplayer controla pausa, retomada, volume e fechamento. Clique no restante do cartão para editar. Os três pontos também oferecem abrir, ouvir e copiar o título.
- A prévia do projeto usa a saída de áudio configurada no motor. O Ambiente usa a saída padrão do WebView2. O Bruma carrega a sessão selecionada para tocar e, ao fechar a prévia, tenta restaurar a sessão anterior se houver uma.
- As preferências de movimento, transparência e reflexo ficam em Ajustes → Aparência. A animação pausa com a janela oculta. Feche o miniplayer se quiser interromper o áudio antes de minimizar.

Escolha o instalador ou a pasta portátil. No primeiro caso os executáveis ficam em %LOCALAPPDATA%\Programs\Bruma Studio. No segundo, mantenha todos os arquivos da pasta juntos. O Windows precisa do WebView2. O instalador cria atalhos, e o desinstalador preserva Dados-v1. Cada cópia tem seus próprios projetos, histórico e configurações.

## Escuta de baixa latência

Em Ajustes → Saída de áudio, escolha a saída. Pare e inicie novamente a reprodução depois de mudar de dispositivo ou de modo. Durante a escuta, essa página mostra a duração do bloco, o tempo até o callback do último salto e a quantidade de amostras em falta. O contador recomeça em cada reprodução.

Para usar SteelSeries Sonar - Gaming, confira no Sonar se a saída Gaming está encaminhada ao seu fone. Deixe Prévia exclusiva desmarcada. O processamento adicional e a transmissão sem fio podem acrescentar latência após a entrega ao dispositivo virtual.

A opção Prévia exclusiva solicita PCM de 16 bits na taxa do dispositivo, reserva a saída para o Bruma e pode interromper outros aplicativos. É opcional e vem desativada. Se o driver recusar o formato, desmarque a opção e reinicie a reprodução. Para manter o caminho de ponto flutuante do mixer do Windows, use o modo compartilhado. O formato da exportação é escolhido separadamente.

## Multipista e instalação na versão 2.13.0

As faixas mostram ganho, pan, M para silenciar, S para ouvir em solo e a quantidade de clipes. A seleção intensifica a cor da própria faixa. Use o botão direito sobre a forma de onda ou o nome da faixa para estender, editar a narrativa pelo Diretor ou excluir. A camada base continua protegida. O controle Mixagem altera apenas a monitoração nativa.

Segure Alt e arraste um clipe ou um intervalo marcado para criar uma cópia. A barra do nome move o clipe. As transições em X preservam os clipes separados. A régua e a agulha permitem navegar com a reprodução ativa. O motor reutiliza áudio já decodificado e mantém a fila anterior disponível até ter amostras do novo ponto.

Feche o aplicativo e o MCP antes de atualizar. Se detectar uma versão anterior instalada, o instalador oferece uma caixa para desinstalá-la primeiro. Desmarcada, a opção faz uma atualização na mesma pasta. Nenhuma das opções mantém duas instalações lado a lado. Dados-v1 e as cópias portáteis ficam fora da remoção. O menu Iniciar, a área de trabalho e a janela exibem a versão. O Windows pode manter o nome antigo em atalhos já fixados. Nesse caso, desafixe e fixe o atalho novo.

## Primeira composição

1. Abra Acervo e confira a pasta Pond5. Clique em Indexar acervo. O Drive pode precisar baixar dados durante a primeira leitura. A biblioteca original permanece externa. Para incluir novas gravações, use Adicionar pasta e aguarde a indexação.
2. Clique em Novo projeto. Para continuar uma sessão, use a capa em Projetos recentes. Ajuste a descrição e escolha de 1 a 660 minutos. A foto aparece em prévia. Clique em Analisar imagem se quiser gerar o título e a narrativa. Para manter a foto no computador, use Local · sem envio. O loop pode usar os três ou cinco minutos finais.
3. Confira a prévia em 16:9 e o título. Clique em **Gerar áudio** no rodapé. A direção local seleciona e combina gravações usando o perfil, os trechos disponíveis e o histórico desta cópia. A pontuação de semelhança compara projetos anteriores. Não é uma garantia de exclusividade ou de ausência de reivindicações de direitos. Em acervos pequenos a composição pode pedir mais material.
4. Use Espaço para tocar ou pausar. Na timeline, selecione e mova clipes, arraste bordas para aparar e use o menu de contexto para cortes. M silencia e S isola. Clique em Inspetor para abrir ou recolher as ferramentas. Manual permite a edição detalhada. Diretor aceita comandos como “reduza o vento”. Equipe permite rodar etapas individuais. Relatório mostra o que foi feito.
5. Limpar som aplica parâmetros conservadores para remover estalos, reduzir subgraves, chiado e aspereza. Use Desfazer e Refazer para comparar. Nivelar usa medições da própria mixagem. Nova variação parte do projeto atual. Os ajustes são gravados no projeto.
6. Ctrl+E abre a exportação. Escolha WAV RF64 de 24 bits, MP3 de 320 kbps ou AAC em M4A. Acompanhe o espaço previsto e a calibração. Os capítulos ficam junto dos arquivos. Para o Audition, use Ctrl+Shift+S e mantenha a subpasta Audio junto do .sesx.

## MCP e direção externa

O Diretor e o chat começam locais. Em Ajustes escolha um provedor por função. Codex, Claude Code e Gemini CLI exigem instalação e autenticação próprias. O adaptador Gemini também verifica a chave configurada. Ao escolher um provedor externo, o pedido e o contexto da cena podem ser processados por ele. As chaves opcionais vão para o cofre do Windows. O app funciona sem esses serviços.

O botão de registro em Ajustes solicita confirmação. Para configurar só um host, use o exemplo abaixo no cliente compatível com mcpServers. Ajuste o caminho se instalar ou mover. O servidor usa Dados-v1 ao lado do próprio executável. Para apontar outra pasta passe --data-dir seguido do caminho. Não inicie o servidor por duplo clique para editar áudio.

```json
{"mcpServers":{"bruma-studio":{"command":"C:/caminho/do/Bruma Studio/Bruma-MCP.exe","args":[]}}}
```

Para Codex, a seção equivalente em config.toml é

```toml
[mcp_servers.bruma-studio]
command = "C:/caminho/do/Bruma Studio/Bruma-MCP.exe"
```

Abra o projeto no Bruma e peça ao host que use project_get_mix_summary. As 17 ferramentas incluem leitura de contexto, busca e análise de gravações, composição, alterações de camadas, variação, diagnóstico e relatório. As ferramentas de edição alteram o projeto ativo. Feche o programa antes de copiar Dados-v1 para backup. O cache e as exportações podem ocupar vários GB.



## Ajustar a duração e os recortes

Clique no valor de horas ou minutos, apague com Delete ou Backspace e digite o novo valor. Pressione Tab para confirmar. O total permitido vai de 1 minuto a 11 horas. Por exemplo, digite 10 e depois 15 para criar 10 h 15 min. Os horários da narrativa acompanham a duração. Os segundos escolhidos na gravação permanecem fixos.

Com uma imagem analisada por um modelo que devolva o mapa, abra **Mapa de camadas**, escolha um som contínuo, edite o JSON e clique em **Aplicar trechos**. Clique em **Gerar áudio** para montar a timeline. Para uma camada de dez horas que comece no zero, use por exemplo

```json
[
  {"de":"00:00:00","ate":"02:00:00","origem":["00:00","00:20"]},
  {"de":"02:00:00","ate":"04:00:00","origem":["01:10","01:40"]},
  {"de":"04:00:00","ate":"10:00:00","origem":"auto"}
]
```

Os horários de projeto usam horas, minutos e segundos. A origem aceita minutos e segundos ou horas, minutos e segundos. Escolha uma gravação longa o bastante, com pelo menos 20 segundos úteis em cada recorte. Cubra a camada inteira em ordem, sem intervalos vazios. Para voltar ao automático, aplique uma lista vazia `[]`. Um trecho que contenha apenas silêncio precisa ser trocado.

O mapa gerado pelo Diretor também aceita `"entrada":{"fade_min":30,"precursor":"vento","precursor_antes_min":5,"compensar":true}` quando a camada de vento possui o identificador correspondente. A compensação é estimada. O motor espaça entradas flexíveis em cinco minutos e preserva os horários explícitos. Confira a mixagem no relatório e ouça as emendas sinalizadas.
# Bruma Studio v2.13.0

## Editor Liquid Glass

A barra superior reúne início e projetos recentes, arquivo, título editável, ato atual, desfazer, refazer, ajustes, fila e exportação. A arte do LCD é procedural. O título altera o nome exibido e preserva a pasta do projeto. Em Arquivo, salve uma fotografia da timeline em JSON fora do pacote de trabalho. Para um backup completo, preserve também os projetos, o acervo e o conteúdo de Dados-v1.

Em Ajustes → Aparência, selecione o tema e uma das quatro atmosferas. Desfoque e opacidade mudam durante o ajuste. A opção do Windows para reduzir movimento desativa o movimento contínuo.

## Multipista e mixer

Use o minimapa para navegar, o seletor de zoom para ampliar e Duração para modificar a sessão. Clique em um ato para ir até ele e dê dois cliques para renomear. O botão + propõe a posição da agulha ou o meio do ato quando já existe um marcador. Ajuste a posição em segundos e confirme. O número de faixas e atos vem do projeto aberto.

No Mixer, ajuste graves, médios, agudos, panorama e ganho. Ao soltar, a alteração entra no histórico e na mixagem nativa. M silencia e S isola. As barras L/R mostram picos de sinal. O volume de escuta da faixa Mixagem controla apenas a monitoração.

Importar áudio copia o som para uma nova faixa na posição da agulha. A cópia usa estéreo de 32 bits e ocupa espaço em disco. O trecho termina no limite da sessão. Os arquivos de origem permanecem intactos.

Prévia sintética oferece uma escuta alternativa com Web Audio. O som acompanha o posicionamento dos clipes e usa o papel da faixa e o nome para escolher a textura. Para conferir o resultado real, use Reproduzir. A exportação continua usando as gravações.

## Reprodução e diagnóstico

A prévia pede um buffer menor em dispositivos compatíveis. Em transições longas, a reprodução estima a diferença de nível em três pontos. O cálculo integral da transição continua disponível na renderização. O motor acompanha a energia do centro e das laterais e suaviza a largura quando há risco de cancelamento. O controle de nível reage à energia de curto prazo da mixagem com base contínua. Não reconstrói som que já esteja ausente na gravação.

As medições salvas por uma versão antiga permanecem históricas. Gere uma nova prévia para ouvir o motor atualizado. Consulte Validacao.md para o escopo dos testes.
