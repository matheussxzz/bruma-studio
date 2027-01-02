# Bruma Studio 3.25.0 • Creative Intelligence

## Novidades da 3.25.0

- **Tela branca corrigida.** Ao gerar o áudio, a tela de andamento volta a aparecer. Desde a 3.20.0 ela abria sem estilo, branca e com barras de rolagem, enquanto a composição seguia por trás.
- **A montagem começa na hora.** O motor monta o áudio assim que você clica em Gerar áudio, Nova variação ou Refazer, com o título, a narrativa, os atos e o mapa de camadas já prontos. Antes, com uma IA em "IA da direção do som", ele esperava de 1 a 2 minutos por ajustes de volume e posição.
- **Esperar a IA virou opção.** Para manter esses ajustes, marque "Esperar a IA ajustar volumes e posições" no Diretor, abaixo de IA da direção do som. Com um chat externo (MCP), nada muda.

## Novidades da 3.24.0

- **Áudios do projeto.** No Diretor, abra Áudios do projeto e marque as gravações, uma a uma ou a pasta inteira. O áudio usa só as marcadas, do começo ao fim, e a IA escreve títulos, atos e mapa de camadas a partir delas. Sem nenhuma marcada, o Bruma escolhe no acervo inteiro, como antes.
- O chat do projeto informa quantas marcadas entraram e quais ficaram de fora. É preciso ao menos um som contínuo; só trovões não formam a base. Com poucas gravações, os sons se repetem mais, e a exportação pede confirmação se elas já foram usadas em outros vídeos.
- **Títulos sem abertura repetida.** A IA recebe os títulos dos seus vídeos recentes e o Bruma confere a resposta. Se um título começar como um recente, ou se dois dos três começarem igual, ele pede outros uma vez, sem refazer a narrativa. O título do mapa de camadas passa pela mesma conferência.
- **Histórias diferentes.** A IA também recebe os acontecimentos sonoros recentes, para escolher outro detalhe da foto e outra sequência nos cinco atos.
- A troca de títulos usa uma chamada a mais da sua conta de IA, só quando há repetição. A visão local (Qwen) ainda não recebe o histórico.

## Novidades da 3.23.0

- **Sessão leve do Audition.** Em Arquivo > Sessão leve do Audition, o Bruma gera um `.sesx` com cada corte e emenda editável. Cada gravação é copiada uma vez, já em 48 kHz, para a subpasta `Audio`. Fica pronta em segundos e ocupa pouco espaço.
- **O que a leve não leva.** Efeitos, reverberação, movimento de pan, largura do estéreo e a leve desafinação de cada pedaço. Para o som do Bruma, use Arquivo > Sessão do Audition (Ctrl+Shift+S), que continua igual: uma faixa por camada, com os efeitos gravados.
- **Projetos longos.** Um projeto de 10 horas virou 30.849 clipes: o Bruma gerou a sessão em 18 segundos, mas o Audition levou cerca de 3 minutos e 4 GB de memória para abrir.
- Trechos que se sobrepõem além da emenda vão para uma faixa extra com o mesmo nome e "(2)".

## Novidades da 3.22.0

- **Pasta do áudio no Diretor.** Ao criar o projeto, escolha onde ficam o áudio final e os áudios usados. As variações do projeto usam a mesma pasta. Sem escolha, vale a pasta dos Ajustes.
- **Áudios usados.** Na exportação, o Encoder guarda uma cópia de cada gravação que toca no vídeo em `Áudios usados`, ao lado do áudio final. O acervo não é alterado. Em qualquer projeto, a janela de exportação liga ou desliga a cópia e mostra o espaço necessário.
- **Botão da fila.** O andamento da exportação aparece inteiro no topo do editor, sem texto espremido.

## Novidades da 3.21.0

- **Ícone novo.** Uma gota de chuva entra na bruma, que tem a forma de uma onda sonora. Ele aparece no programa, no instalador, nos atalhos e nas telas. Nos tamanhos pequenos, um desenho mais simples mantém a gota legível.

## Novidades da 3.20.0

- **Abre mais rápido.** Os projetos aparecem sem esperar a busca dos dispositivos de áudio, e a janela já nasce escura.
- **Capas leves.** A tela inicial usa miniaturas guardadas no cache, em vez das imagens originais. A aba Projetos rola sem travar e usa muito menos memória.
- **Editor sem pausas.** Salvar, desfazer, refazer e preparar o som não param mais a janela. O editor carrega logo após a abertura, e o primeiro projeto abre mais rápido.
- **Desfazer rápido.** Vários "desfazer" ou "refazer" seguidos são todos aplicados. Antes, os que chegavam durante o anterior se perdiam.
- **Telas.** O título do projeto ocupa até duas linhas, a grade alinha com o resto da tela, e o projeto sem mixagem mostra um aviso com botão.
- **Gravações na nuvem.** A forma de onda de uma gravação longa é lida em paralelo, e a tela avisa enquanto as gravações são baixadas.
- **Volume da amostra.** Antes da exportação, o relatório diz que o volume mostrado é de um trecho de 6 segundos.

## Novidades da 3.19.0

- **Volume:** misturas com gravações muito baixas, como as de dentro do carro, agora chegam ao volume alvo. O aumento máximo passou de 25 para 36 dB, com aviso quando passa de 25.
- **Trovões por texto:** o número pedido é respeitado ("coloque mais 4 trovões"). Sem número, um vídeo de 10 minutos recebe de 3 a 4.
- **Trovões discretos:** os pedidos por texto ficam abaixo da base da chuva, como na composição automática, e não encostam nos que já existem.
- **"Diminuir trovões"** num áudio sem trovões avisa, em vez de criar um. Vale para as outras camadas.

## Novidades da 3.18.0

- **Base reprovada não volta.** Quando a gravação da base repete vídeos anteriores, o Bruma procura outra do mesmo tipo no acervo inteiro. Antes ele insistia nas primeiras da busca e recusava cenas de carro e de asfalto. Os limites de 18% e 25% são os mesmos.
- **Vale também ao continuar.** As gravações reprovadas ficam de fora como base e como parceira da base, inclusive a cópia em mp3 ou wav.

## Novidades da 3.17.0

- **Junta a 3.15.0 e a 3.16.0**, que saíram da 3.14.0 em separado.
- **Instalador mais simples.** Ele remove a versão anterior por padrão e troca os atalhos antigos "Bruma Studio v3.x + IA local" por um só, "Bruma Studio + IA local". O servidor MCP pode ficar aberto durante a instalação. Dados-v1 não é alterada.

## Novidades da 3.16.0

- **Menos recusas por repetição.** O corpo da chuva procura no acervo inteiro, e não só nas primeiras gravações da busca. Os limites de 18% e 25% são os mesmos.
- **Troca só o que precisa.** Quando um arranjo é reprovado, sai a gravação que basta para voltar ao limite. As que cabem sozinhas continuam.
- **Cena de carro.** As camadas de gotas e de chuva aceitam gravação feita dentro do carro, sem motor nem trânsito.
- **Base sem eco.** A gravação da base não volta em outra camada, nem pela cópia em mp3 ou em outra pasta.
- **Camada de fora só no fim.** Uma camada só sai depois de três tentativas, se já reprovou e se só restam gravações recentes do canal.
- **Continuar de onde parou.** O projeto recusado lembra as gravações que reprovaram, e a mensagem diz quais camadas ficaram sem opção.

## Novidades da 3.15.0

- **Histórico à prova de falha.** Se o catálogo estiver ocupado ou falhar quando a exportação termina, o Encoder guarda um recibo e o histórico de originalidade é completado na próxima abertura ou auditoria. Antes, a obra ficava como rascunho e uma cópia dela passava sem bloqueio.
- **Porcentagem com duas casas no bloqueio.** 18,04% não aparece mais como "18.0% (limite 18.0%)".

## Novidades da 3.14.0

- **Seleção de tempo.** Arraste na régua, ou use a ferramenta **Tempo** (T) sobre as faixas, para marcar um intervalo. Dá para apagar, puxar o resto (Shift+Del), copiar, colar, inserir silêncio e aplicar ganho ou fade.
- **Ripple.** Shift+Del num clipe fecha o buraco, e Shift + arrastar a borda leva os clipes seguintes. O botão **Ripple** deixa isso sempre ligado. A duração da sessão não muda.
- **Envelopes editáveis.** Volume e pan, do clipe ou da faixa: clique cria um ponto, arrastar move, Alt + clique apaga, Shift + arrastar move o trecho e o botão direito no ponto alterna entre reta e suave.
- **Loop, marcadores e atos.** Ctrl+L repete a seleção, **Emenda em loop** repete a transição, M cria um marcador e o botão **Marcadores** abre a lista. Marcador não vira capítulo no vídeo.
- **Emendas, fades e ganho no clipe.** Botão direito na emenda escolhe a curva e a duração. No clipe selecionado, arraste os quadradinhos para o fade e a linha para o ganho.
- **Encaixe, ordem e atalhos.** S liga o encaixe, com tolerância ajustável. Arraste o nome da faixa para mudar a ordem. F1 mostra todos os atalhos e deixa trocar as teclas.
- **Repetir com variação.** Trovões se repetem por padrão em intervalos sorteados de 2 a 7 minutos, com volume e lado diferentes.
- **Variação mais original.** A repetição dentro do próprio vídeo entra no veredito, e cada nova variação muda a gravação principal ou o arco dos atos. **Manter meus ajustes** preserva o que você mexeu à mão.
- **Efeitos prontos.** Cada preset aplica sempre os mesmos valores, sem somar ao anterior.

## Novidades da 3.13.0

- **Originalidade por canal.** O relatório mostra o maior vídeo, o acumulado no canal e o acumulado geral. Dentro do mesmo canal, um vídeo novo repete no máximo 18% de cada anterior; em qualquer canal, 25%. O acumulado avisa acima de 30% e bloqueia acima de 45%.
- **Rascunho e publicado.** Só vídeos publicados bloqueiam. O Encoder marca o projeto ao concluir, e Inteligência > Originalidade tem o botão manual e os limites.
- **Histórico protegido.** O histórico de originalidade tem uma cópia fora do cache, volta sozinho se o catálogo for apagado e entra no backup criptografado. Em Inteligência > Backup, dá para reconstruí-lo pelos projetos salvos.
- **Originalidade antes de exportar.** Se a mixagem repetir demais o que já foi publicado, a exportação mostra a porcentagem e os trechos, e oferece trocá-los numa nova variação ou exportar mesmo assim. O MCP informa as mesmas porcentagens do relatório.
- **Impressão digital acústica.** Cada exportação guarda uma assinatura do som final (cerca de 4 KB por hora), e o relatório mostra a semelhança com o vídeo exportado mais parecido. Vídeos antigos só ganham a assinatura se forem exportados de novo.
- **Busca no acervo.** Nomes em inglês, grudados ou com código numérico agora rendem etiquetas em português. O acervo é reetiquetado sozinho na primeira abertura, sem reler os áudios.
- **Exportações longas.** O limitador de picos ficou várias vezes mais rápido em cenas de tempestade. O loop contínuo usa o processamento paralelo no vídeo todo, menos na cauda de 3 ou 5 minutos. As gravações guardadas inteiras na memória têm teto de 1 GB.
- **Recursos de sono.** No painel **Manual**, em **Sono (vídeo inteiro)**: cama de ruído rosa, marrom ou grave quente por baixo da chuva (marrom a −28 dB nos vídeos novos de Dormir Profundo), modo fone BS2B com atraso entre os ouvidos e batida binaural opcional, desligada por padrão e só nos primeiros minutos. O Calor Analógico agora age só abaixo de 600 Hz.
- **Fila do Encoder:** reenviar, subir e descer tarefas, pausar a próxima, limpar concluídos, limitar a CPU em 50% ou 75% e aviso do Windows ao concluir. O histórico guarda até 150 tarefas.
- **Reverb natural e espaços.** O reverb ganhou um eco denso, sem tom metálico. Em cada faixa dá para trocar por Cabana de Madeira, Sala com Janela de Vidro, Vale Aberto ou Floresta Úmida, ou por um `.wav` seu na pasta `Dados-v1/IRs`. A janela, a largura e a distância acompanham os atos da narrativa.
- **Trovões e emendas mais naturais.** O trovão distante perde agudos e ganha eco, e um não muda mais a posição do outro. Em Dormir Profundo, Acalmar e Meditar, os estalos secos são arredondados. A chuva evita emendar em estalos e saltos de volume, e as camadas novas recebem uma micro-afinação sutil.
- **Volume e pico por formato.** MP3 e M4A não saem mais baixos que o WAV: só os picos altos são contidos. Depois de medir, o Encoder regrava o arquivo que passar do teto e avisa se ainda sobrar excesso.
- **Exportação cancelada não deixa WAV.** O áudio é gravado em `.wav.part` e só vira `.wav` quando termina.
- **Menos acesso.** A janela só lê arquivos dos projetos e não executa script embutido na página. Os caminhos fixos saíram do código: a pasta da IA local pode ser informada na variável `BRUMA_IA_LOCAL`.
- **Gravações novas primeiro.** O Curador prefere as nunca usadas e descansa as que tocaram nos últimos 5 vídeos do canal.
- **Editor mais direto.** Atalhos funcionam mesmo com um deslizante em foco: ← e → andam 10 s, com Shift 1 min, Home volta ao início e Ctrl+1 a 4 abrem Diretor, Manual, Relatório e Equipe. Com zoom, a roda do mouse rola a timeline para os lados, e há barra de rolagem horizontal.
- **Duplicar sem cobrir.** A cópia vai para o próximo espaço livre da camada ou, se você preferir, empurra os clipes seguintes. Colar por cima de outro clipe gera aviso.
- **Respostas visíveis.** A indexação do acervo e o Nivelar mostram o andamento, e o Nivelar informa o volume de cada faixa antes e depois. Textos e controles ficaram legíveis nos temas claro e escuro.
- **Repetição dentro do vídeo.** O relatório mostra quanto o vídeo volta às próprias gravações, e uma nova variação não é comparada com o próprio rascunho.
- **Modelo de som do canal e respiração orgânica.** Em Inteligência > Canais, cada canal guarda EQ, reverb, cama de ruído, modo fone e sensações. O botão ≈ da faixa varia o volume devagar, em até 1,5 dB.

## Novidades da 3.12.0

- **Aprovar antes de renderizar.** O LOFTPIX STUDIO abre aqui o áudio que o agente criou, já na timeline. Ouça, ajuste se quiser e aprove no LOFTPIX. O arquivo sai como estiver na timeline.
- **Ajustes por texto e canais.** O agente aplica na mistura o que você pedir no chat do LOFTPIX, e um canal criado lá aparece também aqui.

## Novidades da 3.11.0

- **Modo agente.** O LOFTPIX STUDIO (ou outro programa) pode pedir um áudio completo ao Bruma: ele lê a imagem do vídeo, escreve o título e a narrativa, monta as camadas e exporta o MP3 pelo Encoder. O projeto aparece na lista do Bruma, no canal certo, e pode ser editado como qualquer outro. A janela aberta e o projeto em edição não são alterados.
- A conexão usa o contrato de PROTOCOLO-AGENTE.md e o arquivo `bruma-agente.json`, que fica ao lado do programa e acompanha as atualizações.
- **Fotos grandes.** Uma imagem de mais de 4 MB agora vai reduzida para a IA. Antes, uma foto 5K de 29 MB fazia a análise falhar com "A IA não conseguiu ver a imagem".

## Novidades da 3.10.0

- **Analisar vídeo.** Em Novo projeto, clique em Analisar vídeo ou solte um arquivo de até 15 segundos (MP4, MOV, M4V, WebM, MKV ou AVI). A IA da imagem recebe nove quadros em ordem, lê o que se move e escreve o título e a narrativa sonora. A narrativa cobre a duração do projeto, não só a do vídeo. Um quadro do vídeo vira a capa. Ver quadros abre o que a IA recebeu.
- O áudio do vídeo não é usado. A opção Local · sem envio lê só as cores: para o movimento, escolha uma IA com visão. Provedores externos recebem os quadros, não o arquivo de vídeo.

## Novidades da 3.9.0

- **Base da chuva.** Em Novo projeto, escolha onde a chuva bate ou deixe em Automática. Ouvir e escolher toca as gravações do acervo e permite fixar uma. A escolha vence o título e a imagem.
- **Copiar na timeline.** Segure Alt e arraste o clipe, use Ctrl+D ou clique em Repetir… O botão direito no clipe copia, cola, repete, muda o volume e exclui.
- **Sugestões.** Em + Nova, ouça e adicione ideias do acervo para a cena. Pedir ideias à IA usa o modelo do Chat.

## Direção Criativa Multi-IA

Em Novo projeto, use Individual para um único descritor. Para combinar propostas, selecione Multi-IA antes de carregar a foto. O modo equipe é opcional por cena e requer Claude Code e Codex instalados e autenticados. Escolha o redator e o revisor. A pré-análise Qwen 4B é opcional. Se o Ollama não estiver disponível, desmarque essa opção.

Para incluir Antigravity, abra a seção correspondente, copie o pedido, envie a mesma foto com o texto no chat e cole a resposta JSON. O Bruma valida a estrutura, mas não autentica o autor nem a foto da resposta importada. Renove a contribuição ao mudar o pedido ou a imagem. Clique em Analisar imagem. A análise em equipe é sempre manual. As etapas externas recebem imagem, pedido e propostas. O planejamento também pode enviar nomes das gravações elegíveis e referências recentes. Para permanecer no computador, use Individual com Qwen e motor interno.

O roteiro comum pede três títulos e cinco atos. Os pesos de duração determinam os horários. Consulte Propostas e títulos para ler os rascunhos e escolher um título. O revisor pode ajustar a divisão e o título no mapa final para respeitar a cena e o acervo. A direção do som na criação continua disponível separadamente. Interromper descarta a resposta pendente e evita as etapas seguintes, mas uma chamada já enviada pode terminar no provedor. Se uma etapa falhar, a última proposta disponível fica para edição. O relatório de originalidade continua local. A exportação é feita pelo Encoder.

## Revisão 3.1
O editor e a fila usam a mesma identidade de revisão, com compatibilidade para o arquivo de edição salvo na versão 3.0. A auditoria tenta completar o perfil de cada gravação utilizada que ainda não tenha análise. Se a origem estiver indisponível, confira o indicador de cobertura.

Na exportação contínua, computadores com núcleos suficientes podem preparar blocos das faixas simultaneamente ao processamento do master. A fila de cada faixa conserva a sequência temporal dos efeitos. O limitador usa um limite matemático para evitar interpolações desnecessárias. Continua ativo em todo o áudio.

O tempo restante inclui uma estimativa da leitura final baseada em uma medição de referência de 285 vezes a duração por segundo. A velocidade varia conforme a máquina e os formatos. O tempo decorrido continua visível durante a conferência.

## Atualização no Windows
Feche o Studio, o Encoder e os servidores MCP que estiverem usando a instalação. Guarde uma cópia de Dados-v1, das pastas de projeto externas e do acervo. Execute o instalador x64 mantendo a opção de desinstalação desmarcada. Não apague Dados-v1. Em uso portátil, leve a pasta de dados para junto dos executáveis e mantenha o FFmpeg.

## Criar e revisar
Em Novo projeto, escolha o canal ou use +. Nomeie o perfil e, se desejar, preencha o grupo, idioma dos títulos locais, cor, assinatura sonora e restrições. Em Inteligência → Canais você pode atribuir os projetos da v2 sem regravar as timelines. Os que não receberam uma associação aparecem no canal padrão. A criação de variações herda a associação. Exportações antigas sem um comprovante v3 não viram publicações automaticamente.

O motor mantém a análise existente do catálogo e a busca por gravações compatíveis. Acrescenta pressão de uso maior para exportações recentes do mesmo canal, intermediária para o grupo e menor para outros canais. O aprendizado identifica categorias frequentes nas dez últimas obras e orienta variações. Reiniciar as preferências preserva o histórico. O histórico permanente usa a mistura entregue pelo Encoder e registra a mesma revisão uma vez por canal, mesmo se o usuário solicitar WAV e MP3. A fila guarda o canal no momento do envio. O módulo Chuva e a sessão do Audition usam fluxos independentes.

Na timeline, abra Revisar. O índice interno compara a revisão a cada exportação anterior. Os componentes são arquivo (40%), posição de origem (30%), alinhamento temporal (12%), vocabulário da narrativa (10%) e proximidade acústica de fontes diferentes (8%). A aproximação acústica usa categoria, duração, centroide espectral, densidade de transientes e intensidade. As barras mostram semelhança e o índice principal mostra diversidade. O índice é heurístico e não certifica autoria nem aprovação do YouTube. Use os marcadores para ouvir o contexto. Sugestões de troca exigem sua confirmação. Confira o resultado e use Desfazer no editor se necessário.

## Modelos
Integrado mantém os provedores configurados na v2. Em IA local escolha Local, Híbrido, Externo ou Automático e salve. A primeira carga pode ultrapassar um minuto. Local usa a visão Qwen e o motor de composição interno. No Automático a visão prefere 2B durante a exportação. Híbrido permite direção pelo provedor configurado nos Ajustes. O modo Externo usa as funções existentes e depende da configuração de um provedor compatível. Confira as permissões antes de enviar contexto. Assistentes MCP podem precisar de interação no aplicativo correspondente. O chat e as ferramentas separadas mantêm ajustes próprios.

Use o Ollama na porta local 11434 ou um servidor portátil preparado na porta 19473. Os modelos opcionais Qwen3-VL Instruct não estão incluídos no instalador. Abra o serviço, escolha 4B ou 2B, clique em Listar modelos e, se necessário, Baixar modelo. Baixar e atualizar requer internet. Remover do disco afeta o modelo compartilhado pelo Ollama. O script scripts/Iniciar-IA-local.ps1 aceita -Pasta apontando para a pasta que contém runtime/ollama.exe e models.

## Dados
O banco fica em Dados-v1/CreativeMemory, isolado por instalação. O catálogo reconstruível permanece em vault-cache. Escolha uma pasta local e opcionalmente outra do Google Drive. Crie uma senha de pelo menos dez caracteres, guarde-a separadamente e clique em Salvar e copiar. A senha é necessária para recuperar os dados. Backups usam PBKDF2-SHA256 com 600 mil iterações e AES-256-GCM. A cópia automática exige o cofre do Windows e pode levar alguns segundos após uma exportação. Verifique a última cópia e a sincronização no Drive. A restauração verifica a senha e insere registros ausentes sem substituir as obras existentes. As cópias de memória não incluem mídias, modelos, pastas de projeto nem credenciais.



# Bruma Studio v3.25.0

## Bruma Encoder · v3.25.0

Em Exportar, selecione os formatos e clique em Enviar ao Encoder. Para gerar só MP3, escolha MP3 + AAC e desligue AAC. O Bruma Encoder abre em uma janela própria. Acompanhe o tempo estimado, cancele tarefas ou abra a pasta do resultado. O botão Fila no Studio traz a janela de volta.

Assim que a tarefa aparecer na fila, você pode editar outro projeto ou fechar o Studio. A fila guarda a mixagem do momento do envio. Mantenha o computador ligado e os arquivos de origem disponíveis. Com tarefas ativas, fechar a janela do Encoder a minimiza. Se o processo for interrompido à força, reenvie a tarefa interrompida. As tarefas que estavam aguardando continuam na fila ao abrir o Encoder.

Os projetos são exportados um de cada vez. Dentro de cada projeto, o motor processa faixas em paralelo e preserva a ordem da soma. A verificação final mede o arquivo entregue. A exportação de sessão do Audition e a renderização do módulo Chuva continuam nos fluxos próprios do Studio.

## Ganho manual e teste de regressão

A escala manual de −48 a +12 dB está em engine/src/edl.rs, config/edl.schema.json e ui/src/components/timeline/levels.ts. O componente TrackLevels mantém o valor temporário durante o arraste. Ao soltar, a edição é aplicada sobre a sessão corrente. Durante a reprodução, a prévia nativa usa a fila do studioStore. O motor suaviza o ganho em 30 ms.

Execute node --test ui/tests/*.mjs scripts/*.test.mjs e cargo test --workspace --locked. Consulte [Validação](4%20-%20Documentacao/Validacao.md) para reproduzir o teste no executável.

## Início

Em Ajustes, escolha o tema, a atmosfera e o nome exibido na saudação. Use Todos os ajustes para dispositivos, modelos e armazenamento. No Acervo, pesquise categorias e ordene por quantidade ou nome.

## Carregamento e controles da v3.25.0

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

Aplicativo para Windows x64 em Tauri 2, Rust e React. Derivado da cópia autorizada de Pluvora Audion 7.3.4. Este é o ponto inicial do versionamento Bruma. Os identificadores internos de alguns crates, comandos e do formato .audionproj foram mantidos para compatibilidade. O pacote web do Ambient Town foi excluído.

## Compilar

Use PowerShell 7, Node com npm, Rust estável MSVC, Visual Studio Build Tools para C++, WebView2 e NSIS 3. O script procura makensis na instalação local do Tauri ou no PATH. O parâmetro Ffmpeg aponta para a pasta da distribuição Windows com bin/ffmpeg.exe, README.txt e LICENSE.

```powershell
./Build.ps1 -Ffmpeg C:\ffmpeg
cargo test --release --workspace --no-fail-fast
```

Execute na raiz desta pasta. O script instala as dependências pelo lockfile, compila a interface e os binários, copia os arquivos para a pasta portátil em `out/2 - Programa portatil` e gera instalador, ZIP e SHA256.txt. O ZIP usa uma lista explícita de arquivos. Não adicione dados pessoais à pasta ffmpeg. Para testar as credenciais, use uma sessão interativa de Windows. O teste cria e apaga uma credencial fictícia.

## Arquitetura

- ui/src/App.tsx gerencia transporte nativo, eventos e janelas. Start.tsx traz biblioteca, cenas, criação e projetos. Desk.tsx conecta a timeline de canvas, as ferramentas de tratamento e o painel de edição. bruma.css e desk.css acompanham o tema do sistema.
- ui/src/components/timeline usa TimelineStage e clipEdits. As formas de onda e o mapa de navegação compartilham a seleção com o painel RightDock. ui/src/stores/studioStore.ts persiste versões e coordena o áudio. Há componentes legados de referência fora do fluxo de produção em ambient, home e intake. Não reative a antiga ponte web sem revisar suas dependências.
- src-tauri/src/main.rs conecta a interface ao motor e aos provedores opcionais. A janela usa com.bruma.studio.v1. O nome do serviço de credenciais é bruma-studio-v1.
- engine/src mantém análise e catálogo SQLite, seleção por perfil, histórico, remix com semente, processamento por blocos, reprodução e exportação. render.rs produz WAV RF64, integra o FFmpeg e escreve capítulos. sesx.rs produz a sessão do Audition.
- mcp-bridge/src/main.rs implementa JSON-RPC em stdio. Os binários internos audion-studio-ai, audion-studio-mcp e audion-rain são empacotados como Bruma Studio, Bruma-MCP e Bruma-Chuva. O Build.ps1 também cria Bruma Encoder.exe a partir do mesmo binário do Studio. O nome do executável ou o argumento --encoder inicia a fila independente, sem carregar o editor.
- installer.nsi é a receita de instalação usada por Build.ps1. Os arquivos antigos em scripts e src-tauri/windows não fazem parte da distribuição.

## Validar uma atualização

1. Faça uma branch de trabalho a partir de main. Mude a versão do aplicativo nos manifestos. Use npm version com --no-git-tag-version dentro de ui para atualizar os campos de versão do pacote. Evite substituição global nos lockfiles, pois dependências têm versões independentes.
2. Rode npm ci --prefix ui, npm run build --prefix ui e node --test ui/tests/*.mjs. Confira o Cargo.lock e rode cargo test --workspace --locked --no-fail-fast com BRUMA_DATA_DIR apontando para um perfil de teste.
3. Execute ./Build.ps1 -Ffmpeg C:\ffmpeg em PowerShell 5.1 ou 7. A pasta ffmpeg extraída do portátil também serve. Os pacotes ficam em out. O parâmetro -SomentePacote pressupõe binários já compilados para esta versão.
4. Verifique a instalação em perfil de teste, a atualização preservando Dados-v1 e o ZIP em outra pasta. Confira criação, prévia, edição, exportação e versão do MCP.
5. Atualize README, guia e SHA256.txt a partir de out/SHA256.txt após aprovar os pacotes. Publique o commit revisado em main, marque a versão e anexe instalador, ZIP portátil e hashes à release. Mantenha dados de usuário e chaves fora do Git.

## Atualizar

Crie uma cópia da versão antes de alterar. Atualize Cargo.toml, src-tauri/tauri.conf.json e ui/package.json juntos, atualize os lockfiles e o Leia-me. Preserve Dados-v1 e a identidade do app nas atualizações compatíveis. Teste migrações com BRUMA_DATA_DIR apontando para uma cópia. Não registre um MCP de teste por cima do MCP em uso. Confira as versões no EXE e no handshake, valide os arquivos do ZIP e repita os testes de edição e exportação.


A dependência local vendor/cpal preserva a licença de CPAL 0.15.3 e adapta a inicialização WASAPI para negociar o período compartilhado via IAudioClient3, com fallback para Initialize. Mantenha a pasta ao recompilar.

O fork local também inclui BufferSize::Exclusive em Windows. O fluxo usa um bloco completo por evento no modo exclusivo. A seleção é opcional e afeta apenas a prévia nativa.

