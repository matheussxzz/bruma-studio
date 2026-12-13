# Bruma Studio v2.17.0

## Bruma Encoder · v2.17.0

Em Exportar, selecione os formatos e clique em Enviar ao Encoder. Para gerar só MP3, escolha MP3 + AAC e desligue AAC. O Bruma Encoder abre em uma janela própria. Acompanhe o tempo estimado, cancele tarefas ou abra a pasta do resultado. O botão Fila no Studio traz a janela de volta.

Assim que a tarefa aparecer na fila, você pode editar outro projeto ou fechar o Studio. A fila guarda a mixagem do momento do envio. Mantenha o computador ligado e os arquivos de origem disponíveis. Com tarefas ativas, fechar a janela do Encoder a minimiza. Se o processo for interrompido à força, reenvie a tarefa interrompida. As tarefas que estavam aguardando continuam na fila ao abrir o Encoder.

Os projetos são exportados um de cada vez. Dentro de cada projeto, o motor processa faixas em paralelo e preserva a ordem da soma. A verificação final mede o arquivo entregue. A exportação de sessão do Audition e a renderização do módulo Chuva continuam nos fluxos próprios do Studio.

# Bruma Studio v2.16.0

## Ganho das faixas

Arraste a barra à esquerda do valor em dB ou clique no número, digite por exemplo +8,5 e pressione Enter. Esc cancela a digitação. As setas do controle deslizante ajustam 0,1 dB por vez. A timeline e o mixer aceitam de −48 a +12 dB. Durante a reprodução, o ajuste é ouvido ao arrastar. Soltar o controle grava uma alteração no histórico.

Para ouvir a faixa sozinha, use S. Se estiver silenciosa, confira M e se outra faixa está em solo. A meta de LUFS da exportação ainda controla o volume geral da mixagem.

## Projetos copiados

Ao restaurar Dados-v1 em outra pasta, a lista e o editor passam a usar o caminho encontrado no perfil atual. Mantenha a extensão .audionproj nas pastas das sessões.

## Diretor de som e exportação

O Diretor distingue pedidos como “sem trovões, com vento” e calcula a frequência de eventos a partir de intervalos. O seletor de gravações evita sirenes quando elas não fazem parte da cena. A janela de exportação permite corrigir a pasta após falhas e descarta estimativas antigas. Os atalhos do menu respeitam as caixas de diálogo abertas.

# Bruma Studio v2.15.0

O editor se abre automaticamente após a composição e ao gerar uma variação. Com movimento reduzido, as ações de conclusão aparecem imediatamente. O Início recupera a névoa móvel, a luz da cabana e a resposta ao ponteiro. Em Ajustes, escolha se o Bruma deve seguir a preferência de movimento do Windows.

# Bruma Studio v2.13.0

## Início · v2.14.0

Em Ajustes, escolha o tema, a atmosfera e o nome exibido na saudação. Use Todos os ajustes para dispositivos, modelos e armazenamento. No Acervo, pesquise categorias e ordene por quantidade ou nome.

Ao concluir, o cartão Paisagem sonora pronta permanece aberto. Ouvir prévia usa o áudio do projeto. Refazer gera uma variação em outra sessão e preserva a anterior. Abrir no editor mostra a sessão. Em Aparência, ative a opção de seguir a transparência reduzida do Windows se preferir. As opções de movimento reduzido continuam disponíveis.

---

# Bruma Studio v2.12.0 · Diretor de som

- A barra acompanha os percentuais reais do motor e para ao alcançar o último valor recebido.
- Ver progresso mostra as etapas, medições e o log. A rolagem mantém sua posição durante a leitura.
- A borda tem controle em Aparência. A tela respeita as preferências de movimento e transparência do sistema.
- A confirmação de cancelamento permite voltar com Esc e escolher a ação com Tab.

[Conferir testes e capturas](Validacao.md)

---

# Bruma Studio v2.11.0

## Carregamento e controles da v2.11.0

O Diretor de som usa o cartão e as animações do modelo Liquid Glass enviado. Ver progresso abre a lista de etapas e o log. Para interromper a montagem, clique em Cancelar e confirme em Cancelar geração. Continuar fecha a confirmação.

Nas etapas longas, a barra faz uma estimativa entre os avisos do motor. Passe o cursor sobre a barra para consultar o último percentual confirmado. Os 100% dependem da conclusão do trabalho. O relógio mostra o tempo real.

A janela do Windows passa a fornecer os dois tamanhos de ícone. O ganho e o panorama das faixas têm os controles centralizados.

---

# Bruma Studio v2.10.0

12 de dezembro de 2026 · Windows x64

- O Início mostra até seis projetos recentes. A biblioteca permite filtrar por sensação e buscar sem acentos.
- Novo projeto traz chuva animada, três cenas editáveis e análise automática opcional. A análise respeita os campos preenchidos. A seleção de exemplos troca as pastas sugeridas pela cena anterior.
- O Diretor de som acompanha a composição e as variações com uma barra de oito segmentos. Você pode cancelar até o início do salvamento final e consultar o progresso detalhado.
- Variações buscam outras gravações compatíveis desde a primeira tentativa. A sessão original continua disponível com suas edições.
- O multitrack permite enquadrar, cortar, duplicar e deslocar clipes pela barra flutuante. A colagem em várias faixas conserva o espaçamento. A tecla Delete exige uma seleção ativa.
- O aplicativo pausa efeitos em segundo plano e evita redesenhar partes da interface que não mudaram.

[Ver guia de uso](Guia.md) · [Ver testes e capturas](Validacao.md)

---

# Bruma Studio v2.9.0

## Camadas e variações na v2.9.0

- **+ Nova** abre o formulário de camada. Experimente o nome “Chuva forte” com “Do início até 5 horas, mais fraca no meio e depois mais forte”. O ponto mais baixo fica em 2h30, com redução de 8 dB na camada. A intensidade retorna ao valor inicial às 5h. Se acrescentar “depois ficar baixa com 30 minutos de crossfade”, o Bruma reduz o ganho dessa camada por mais 30 minutos. Essa transição atua sobre a camada, sem criar outra faixa.
- **Botão direito → Estender** permite somar minutos ou definir o horário final, por exemplo, `06:00:00`. Confira o novo fim e clique em **Estender camada**. O último clipe é o que termina mais tarde na faixa. Para ultrapassar o fim do projeto, aumente primeiro a duração da sessão.
- **Nova variação** cria outra sessão com o mesmo título, a mesma narrativa e outra semente. Se o auditor reprovar a repetição, o Diretor procura alternativas para as gravações livres. As obrigatórias e as janelas de origem explícitas são preservadas. Acervos sem alternativas suficientes ainda podem exigir outros arquivos.
- Para refazer uma camada curta criada na versão anterior, crie a nova, confira o resultado e remova a antiga pelo menu de contexto. O Bruma preserva as edições já salvas.

# Bruma Studio v2.8.0 · Limpeza ao cancelar

Ao cancelar, o Bruma espera o motor parar e apaga os arquivos de trabalho da tentativa, incluindo a cópia da capa, o registro de montagem e os novos arquivos de áudio e formas de onda ainda provisórios. A imagem original, as gravações e o cache anterior são preservados. Se houver conteúdo desconhecido na pasta do projeto, ela é preservada e aparece um aviso. A limpeza vale para cancelamentos nesta versão, sem varrer pastas de versões anteriores.

# Bruma Studio v2.7.0 · Cancelar a criação

Para interromper a montagem, clique em **Cancelar** no Diretor de som. Aguarde a mensagem **Cancelando criação…** desaparecer. O Bruma volta a **Novo projeto** com a imagem, o título, a narrativa e os ajustes da mesma sessão. Você pode editar os campos e clicar em **Gerar áudio** novamente. A nova geração começa do início.

O cancelamento fica disponível até o início da gravação final da timeline e do histórico. Depois desse ponto, o Bruma conclui a gravação e abre o editor. A espera para parar depende da leitura de disco e da operação em andamento. As tentativas canceladas ficam fora de Projetos recentes. A pasta de trabalho e o cache já criado podem permanecer no disco. A preservação do formulário vale enquanto o app permanece aberto.

# Bruma Studio v2.6.0 · Diretor de som

Ao escolher **Gerar áudio**, o Diretor de som mostra a operação em curso e o tempo decorrido. A barra conserva o maior percentual informado durante a composição. Ela pode permanecer parada enquanto o motor prepara gravações ou mede o volume. A etapa e o registro acompanham também novas tentativas.

Em **Ver progresso**, alterne entre **Etapas** e **Log**. Os indicadores mostram reuso de trechos, distância criativa e volume alvo conforme os dados chegam. O alvo em LUFS orienta a mixagem. O volume integrado do arquivo completo só é conhecido depois da exportação.

O editor abre automaticamente assim que o projeto tem timeline e relatório. Em caso de erro, consulte o registro e escolha **Voltar ao projeto**. Durante a composição, Escape e cliques fora do cartão não fecham a tela. O motor não oferece cancelamento dessa operação.

# Bruma Studio v2.5.0

## Novo projeto e sensações

Escolha um perfil antes de analisar a imagem para orientar a narrativa. No computador, os seis presets ficam abaixo do compositor. Em janelas de até 820 px de largura, aparecem no topo. Use as setas para mudar de sensação. A descrição indica como o som evolui. O alvo base é a referência em intensidade equilibrada. O motor ajusta esse valor conforme a intensidade da cena.

Solte uma imagem e clique em **Analisar imagem** quando quiser. Também é possível escrever o título e a narrativa. Use **Prioridades** para escolher gravações ou pastas de preferência. A busca no acervo filtra somente a lista. Para gerar 15 minutos, indique 0 h e 15 min. O botão **Gerar áudio** permanece no rodapé.

# Bruma Studio v2.4.0

## Escolher a saída do miniplayer

Abra Ajustes → Saída de áudio → Saída do miniplayer. A lista mostra primeiro as saídas com menor bloco compartilhado previsto. Para o SteelSeries Sonar, o miniplayer solicita pelo menos 3 ms para evitar que o relógio da prévia avance rápido demais. Esse tempo exclui a transmissão sem fio, o processamento de dispositivos virtuais e o tempo até os fones. A configuração inicial acompanha a saída do editor. Neste PC, use Sonar Gaming para a prévia rápida. Evite o Sonar Chat, que apresentou desvio de tempo mesmo com blocos de 3 ms.

Para testar outro dispositivo, escolha o nome e reabra a prévia de um projeto recente. Um dispositivo escolhido aqui usa WASAPI compartilhado, mesmo quando o editor usa saída exclusiva. Se estiver desconectado, o Bruma tenta a saída padrão do Windows. Se escolher o Sonar, confira o destino do áudio no SteelSeries GG. Para conferir a mixagem, prefira a saída direta dos fones. A opção não modifica a exportação, a reprodução de Ambiente ou o padrão do Windows.

# Bruma Studio v2.3.0

## Retomada do miniplayer

Ao pausar um projeto recente, o Bruma conserva a sessão de áudio e a fila de amostras. Reproduzir retoma do ponto pausado. Fechar o miniplayer libera a saída. A transição dura cerca de 1 ms para suavizar o corte. A primeira abertura do projeto ainda exige preparar a mixagem.

# Bruma Studio v2.2.0

## Minimizar durante a reprodução

O Início acompanha o estado da janela do Windows. Minimizar pausa as animações de chuva, luz, névoa e fundo. Restaurar ou maximizar a janela libera as animações novamente, respeitando as preferências de aparência. Perder o foco para outro programa não equivale a minimizar. Os controles de pausa e volume do miniplayer continuam independentes do estado da janela.

# Bruma Studio v2.1.0

## Ouvir na página inicial

- **Ambiente** toca uma amostra de até 30 segundos em repetição. Use os três pontos ao lado para trocar a paisagem e a gravação. O Bruma procura por palavras no nome e na categoria do acervo. Se não houver correspondência, escolhe outra gravação disponível. O nome aparece no miniplayer.
- **Projetos recentes** permite ouvir a mixagem pelo botão triangular. O miniplayer controla pausa, retomada, volume e fechamento. Clique no restante do cartão para editar. Os três pontos também oferecem abrir, ouvir e copiar o título.
- A prévia do projeto usa a saída de áudio configurada no motor. O Ambiente usa a saída padrão do WebView2. O Bruma carrega a sessão selecionada para tocar e, ao fechar a prévia, tenta restaurar a sessão anterior se houver uma.
- As preferências de movimento, transparência e reflexo ficam em Ajustes → Aparência. A animação pausa com a janela oculta. Feche o miniplayer se quiser interromper o áudio antes de minimizar.

# Bruma Studio v2.0.0

## Do Início ao editor

- O Início exibe capas dos projetos salvos. Use Projetos para procurar pelo título e alternar entre ordem recente e alfabética. Acervo pesquisa categorias sem mudar as pastas.
- Em Novo projeto, arraste uma imagem ou clique em Escolher imagem. A prévia aparece antes da análise. Clique em Analisar imagem para receber a sugestão. Confira o modelo escolhido antes de enviar uma imagem a um provedor externo.
- Ajuste as prioridades, o título, a narrativa e a sensação. Para uma sessão de quinze minutos, informe 0 em Horas e 15 em Minutos. O rodapé indica o que falta para gerar.
- Ao clicar em Gerar áudio, o Diretor mostra o progresso informado pelo motor. Em Ver progresso, role para cima para ler uma mensagem anterior. Volte ao fim para acompanhar novas mensagens. A tela é protegida e o editor abre automaticamente.
- Ajustes → Aparência reúne os temas, quatro atmosferas, o desfoque, a opacidade e os controles de transparência, movimento e reflexo. As preferências ficam no computador, separadas dos projetos.

O formato de projeto continua compatível com a v1.11.0. O pacote portátil novo não inclui as suas gravações nem a pasta de dados anterior. Guarde uma cópia de Dados-v1, das pastas de projetos e do acervo antes de remover qualquer versão.

## Histórico

# Bruma Studio v1.11.0

## Escuta de baixa latência

Em Ajustes → Saída de áudio, escolha a saída. Pare e inicie novamente a reprodução depois de mudar de dispositivo ou de modo. Durante a escuta, essa página mostra a duração do bloco, o tempo até o callback do último salto e a quantidade de amostras em falta. O contador recomeça em cada reprodução.

Para usar SteelSeries Sonar - Gaming, confira no Sonar se a saída Gaming está encaminhada ao seu fone. Deixe Prévia exclusiva desmarcada. O processamento adicional e a transmissão sem fio podem acrescentar latência após a entrega ao dispositivo virtual.

A opção Prévia exclusiva solicita PCM de 16 bits na taxa do dispositivo, reserva a saída para o Bruma e pode interromper outros aplicativos. É opcional e vem desativada. Se o driver recusar o formato, desmarque a opção e reinicie a reprodução. Para manter o caminho de ponto flutuante do mixer do Windows, use o modo compartilhado. O formato da exportação é escolhido separadamente.

## Motor de prévia

A fila mantém uma reserva durante arrastes consecutivos. O motor conserva os inícios de posições recentes e descarta o cache após edições. Os tempos da fila e do callback não medem a chegada física do som ao fone. Consulte Validacao.md para os testes e limites.
