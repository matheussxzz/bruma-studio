# Bruma Studio 3.25.0

Em Ajustes → Conectar e testar, confira as instalações e selecione a IA da imagem. O modo Individual mostra o título e os cinco atos quando a resposta chega. Para provedores diretos, o botão Planejar mapa solicita uma segunda análise. O Antigravity usa a importação da resposta do chat. Para o Qwen, inicie o Ollama local. A análise automática de provedores externos exige ativação e preserva textos já preenchidos.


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
- **Variação mais original.** A repetição dentro do próprio vídeo entra no veredito, e cada nova variação muda a gravação principal ou o arco dos atos. **Manter meus ajustes** preserva o que você mexeu à mão. A chuva principal evita gravações curtas demais para a duração do vídeo.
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

## Análise de imagem

Para a narrativa do Codex, o Bruma solicita uma resposta estruturada. Se faltarem dados, a análise informa o motivo e oferece nova tentativa com a mesma foto ou edição manual.

## Conexões de IA

Verificar novamente consulta o login oficial do Codex e do Claude Code, o estado do Ollama e o registro da ponte do Antigravity. Entre ou refaça o login na janela do provedor. Volte ao Bruma para conferir a sessão. Testar resposta usa uma solicitação curta sem anexar seu projeto e pode consumir cota. Para Gemini CLI, configure a chave em Chaves de API. Uma chave salva indica configuração, não comprova saldo nem acesso a um modelo. A ponte MCP do Antigravity funciona pelo chat externo.

## Canais e identidade sonora

Em Novo projeto, escolha o canal no seletor ao lado de Canais ou use + para criar um. Em Inteligência → Canais, busque pelo nome ou grupo, escolha uma cor e defina a assinatura, o idioma e os sons a evitar. Salvar e usar torna o perfil ativo. O nome de cada canal deve ser único.

Em Projetos e vínculos, procure pelo título e escolha o canal de destino. O vínculo é atualizado imediatamente. As exportações já registradas conservam o canal de origem. Reiniciar o aprendizado só passa a valer ao salvar e preserva o histórico de originalidade. Depois de trocar de perfil, analise a imagem novamente para usar as novas preferências.


## Direção Criativa Multi-IA

Em Novo projeto, use Individual para um único descritor. Para combinar propostas, selecione Multi-IA antes de carregar a foto. O modo equipe é opcional por cena e requer Claude Code e Codex instalados e autenticados. Escolha o redator e o revisor. A pré-análise Qwen 4B é opcional. Se o Ollama não estiver disponível, desmarque essa opção.

Para incluir Antigravity, abra a seção correspondente, copie o pedido, envie a mesma foto com o texto no chat e cole a resposta JSON. O Bruma valida a estrutura, mas não autentica o autor nem a foto da resposta importada. Renove a contribuição ao mudar o pedido ou a imagem. Clique em Analisar imagem. A análise em equipe é sempre manual. As etapas externas recebem imagem, pedido e propostas. O planejamento também pode enviar nomes das gravações elegíveis e referências recentes. Para permanecer no computador, use Individual com Qwen e motor interno.

O roteiro comum pede três títulos e cinco atos. Os pesos de duração determinam os horários. Consulte Propostas e títulos para ler os rascunhos e escolher um título. O revisor pode ajustar a divisão e o título no mapa final para respeitar a cena e o acervo. A direção do som na criação continua disponível separadamente. Interromper descarta a resposta pendente e evita as etapas seguintes, mas uma chamada já enviada pode terminar no provedor. Se uma etapa falhar, a última proposta disponível fica para edição. O relatório de originalidade continua local. A exportação é feita pelo Encoder.

## Escolher as IAs no Novo projeto

Em **IA da imagem**, escolha Qwen3-VL 4B ou 2B para processar no computador. A análise local agora usa a intenção, a duração e os detalhes da imagem para criar três sugestões de título e cinco atos sonoros. Para atualizar uma sugestão antiga, guarde o texto que deseja manter e clique em Analisar imagem. As edições salvas não são reescritas automaticamente.

Em **IA da direção do som**, escolha o motor interno ou um provedor. Os dois seletores permanecem acessíveis em modo local. A seleção fica salva para os próximos projetos. Qwen automático também ativa a direção local. Para combinar Qwen com um diretor externo, selecione o modelo 4B ou 2B e depois o diretor desejado.

Claude Code e Codex dependem das respectivas instalações e contas. Antigravity e outras opções com a marca MCP exigem o chat do assistente. Para uma imagem via MCP, abra a imagem no assistente e cole a resposta nos campos do Bruma. A análise pelo aplicativo não redireciona a imagem para outra IA quando o modelo escolhido está indisponível. Um provedor externo pode receber a imagem, o texto e dados do acervo conforme a etapa.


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

## Diretor de som · v3.13.0

O Diretor alterna texturas dentro das janelas da narrativa, com alvo de seis sons simultâneos. Preserva a base, prioridades, eventos e origens manuais. Pode passar de seis quando necessário para manter os trechos. A timeline comporta até 16 faixas.

## Bruma Encoder

Em Exportar, selecione os formatos e clique em Enviar ao Encoder. Para gerar só MP3, escolha MP3 + AAC e desligue AAC. O Bruma Encoder abre em uma janela própria. Acompanhe o tempo estimado, cancele tarefas ou abra a pasta do resultado. O botão Fila no Studio traz a janela de volta.

Assim que a tarefa aparecer na fila, você pode editar outro projeto ou fechar o Studio. A fila guarda a mixagem do momento do envio. Mantenha o computador ligado e os arquivos de origem disponíveis. Com tarefas ativas, fechar a janela do Encoder a minimiza. Se o processo for interrompido à força, reenvie a tarefa interrompida. As tarefas que estavam aguardando continuam na fila ao abrir o Encoder.

Os projetos são exportados um de cada vez. Dentro de cada projeto, o motor processa faixas em paralelo e preserva a ordem da soma. A verificação final mede o arquivo entregue. A exportação de sessão do Audition e a renderização do módulo Chuva continuam nos fluxos próprios do Studio.

**Windows x64** · [Desenvolver e atualizar](DESENVOLVIMENTO.md)

Para atualizar uma instalação, feche o Bruma e o MCP, faça uma cópia de Dados-v1 e execute o novo instalador. Para a versão portátil, extraia em outra pasta e copie os dados antes da primeira abertura.

## Ganho das faixas

Arraste a barra à esquerda do valor em dB ou clique no número, digite por exemplo +8,5 e pressione Enter. Esc cancela a digitação. As setas do controle deslizante ajustam 0,1 dB por vez. A timeline e o mixer aceitam de −48 a +12 dB. Durante a reprodução, o ajuste é ouvido ao arrastar. Soltar o controle grava uma alteração no histórico.

Para ouvir a faixa sozinha, use S. Se estiver silenciosa, confira M e se outra faixa está em solo. A meta de LUFS da exportação ainda controla o volume geral da mixagem.

## Diretor de som e exportação

O Diretor distingue pedidos como “sem trovões, com vento” e calcula a frequência de eventos a partir de intervalos. O seletor de gravações evita sirenes quando elas não fazem parte da cena. A janela de exportação permite corrigir a pasta após falhas e descarta estimativas antigas. Os atalhos do menu respeitam as caixas de diálogo abertas.

## Início

O Início usa camadas móveis de névoa, chuva, luz na cabana e paralaxe. Em Ajustes, você pode ativar **Seguir movimento reduzido do Windows** ou desligar **Animações, chuva e névoa**. Essas opções não alteram o Windows.

Em Ajustes, escolha o tema, a atmosfera e o nome exibido na saudação. Use Todos os ajustes para dispositivos, modelos e armazenamento. No Acervo, pesquise categorias e ordene por quantidade ou nome.

O Bruma Studio cria e edita paisagens sonoras de chuva para Windows x64. Use suas gravações para compor sessões de 1 minuto a 11 horas com camadas, variações ao longo do tempo e comparação com o histórico local.

Pacotes locais em `out/` após a compilação. [Versões publicadas](https://github.com/matheussxzz/bruma-studio/releases) · [SHA-256](SHA256.txt)

[Guia de uso](4%20-%20Documentacao/Guia.md) · [Novidades](4%20-%20Documentacao/Novidades.md) · [Validação](4%20-%20Documentacao/Validacao.md) · [Revisão da interface e do áudio](4%20-%20Documentacao/Revisao.md)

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

## Minimizar durante a reprodução

O Início acompanha o estado da janela do Windows. Minimizar pausa as animações de chuva, luz, névoa e fundo. Restaurar ou maximizar a janela libera as animações novamente, respeitando as preferências de aparência. Perder o foco para outro programa não equivale a minimizar. Os controles de pausa e volume do miniplayer continuam independentes do estado da janela.

## Ouvir na página inicial

- **Ambiente** toca uma amostra de até 30 segundos em repetição. Use os três pontos ao lado para trocar a paisagem e a gravação. O Bruma procura por palavras no nome e na categoria do acervo. Se não houver correspondência, escolhe outra gravação disponível. O nome aparece no miniplayer.
- **Projetos recentes** permite ouvir a mixagem pelo botão triangular. O miniplayer controla pausa, retomada, volume e fechamento. Clique no restante do cartão para editar. Os três pontos também oferecem abrir, ouvir e copiar o título.
- A prévia do projeto usa a saída de áudio configurada no motor. O Ambiente usa a saída padrão do WebView2. O Bruma carrega a sessão selecionada para tocar e, ao fechar a prévia, tenta restaurar a sessão anterior se houver uma.
- As preferências de movimento, transparência e reflexo ficam em Ajustes → Aparência. A animação pausa com a janela oculta. Feche o miniplayer se quiser interromper o áudio antes de minimizar.

## Interface da versão 2

O Início reúne os projetos recentes. Novo projeto concentra a cena e os ajustes em duas colunas. O Diretor de som acompanha a composição até o editor. Consulte [as telas e os resultados dos testes](4%20-%20Documentacao/Validacao.md).

![Início do Bruma Studio](4%20-%20Documentacao/Inicio-v2.1.png)

![Editor multifaixa do Bruma Studio](4%20-%20Documentacao/Estudio.png)

## Escuta de baixa latência

Em Ajustes → Saída de áudio, escolha a saída. Pare e inicie novamente a reprodução depois de mudar de dispositivo ou de modo. Durante a escuta, essa página mostra a duração do bloco, o tempo até o callback do último salto e a quantidade de amostras em falta. O contador recomeça em cada reprodução.

Para usar SteelSeries Sonar - Gaming, confira no Sonar se a saída Gaming está encaminhada ao seu fone. Deixe Prévia exclusiva desmarcada. O processamento adicional e a transmissão sem fio podem acrescentar latência após a entrega ao dispositivo virtual.

A opção Prévia exclusiva solicita PCM de 16 bits na taxa do dispositivo, reserva a saída para o Bruma e pode interromper outros aplicativos. É opcional e vem desativada. Se o driver recusar o formato, desmarque a opção e reinicie a reprodução. Para manter o caminho de ponto flutuante do mixer do Windows, use o modo compartilhado. O formato da exportação é escolhido separadamente.

## Editor Liquid Glass

Clique no título do LCD para renomear a sessão. Em Arquivo, salve uma cópia da timeline em JSON. No botão + da linha de atos, escolha o instante de um novo marcador. Dois cliques permitem renomeá-lo. Em Ajustes → Aparência, escolha uma das quatro atmosferas, tema, transparência e desfoque.

![Mixer vertical](4%20-%20Documentacao/Mixer.png)

Use Importar áudio para inserir uma gravação local na agulha. O mixer aplica ganho, panorama e EQ de três bandas à sessão. Prévia sintética oferece uma audição alternativa em Web Audio, separada da exportação. Consulte as [novidades](4%20-%20Documentacao/Novidades.md) para detalhes.

## Multipista e instalação na versão 3.13.0

As faixas mostram ganho, pan, M para silenciar, S para ouvir em solo e a quantidade de clipes. A seleção intensifica a cor da própria faixa. Use o botão direito sobre a forma de onda ou o nome da faixa para estender, editar a narrativa pelo Diretor ou excluir. A camada base continua protegida. O controle Mixagem altera apenas a monitoração nativa.

Segure Alt e arraste um clipe ou um intervalo marcado para criar uma cópia. A barra do nome move o clipe. As transições em X preservam os clipes separados. A régua e a agulha permitem navegar com a reprodução ativa. O motor reutiliza áudio já decodificado e mantém a fila anterior disponível até ter amostras do novo ponto.

Feche o aplicativo e o MCP antes de atualizar. Se detectar uma versão anterior instalada, o instalador oferece uma caixa para desinstalá-la primeiro. Desmarcada, a opção faz uma atualização na mesma pasta. Nenhuma das opções mantém duas instalações lado a lado. Dados-v1 e as cópias portáteis ficam fora da remoção. O menu Iniciar, a área de trabalho e a janela exibem a versão. O Windows pode manter o nome antigo em atalhos já fixados. Nesse caso, desafixe e fixe o atalho novo.

## Projetos recentes e linha do tempo

A página inicial usa a foto salva em cada projeto. Clique na capa para reabrir a sessão. Quando a foto não estiver disponível, o cartão usa a paisagem padrão. A aba Projetos permite pesquisar por título.

Depois da análise da imagem, altere as horas e os minutos sem repetir a leitura. O título e a narrativa são preservados, inclusive referências literais a horários. O mapa de camadas, as curvas de volume e os atos acompanham a nova duração.

- Clique na régua para ouvir a partir de um ponto. Durante a reprodução, clique na forma de onda ou use os saltos de dez segundos para mudar a posição.
- Arraste no corpo da onda para delimitar um trecho. Segure Alt e arraste o trecho ou um clipe para a posição desejada, inclusive em outra faixa. Solte o mouse para confirmar. A cópia precisa caber na sessão.
- Para mover um clipe, arraste pela barra do nome. Para aparar, use a borda. A sobreposição na faixa usa transições em X e mantém os clipes editáveis. Para voltar atrás, use Desfazer.
- A linha de atos acompanha os marcadores do projeto e o zoom. O painel Mixer reúne os controles das faixas.

## Novo projeto

Arraste uma imagem para o Diretor de som. Ajuste título, narrativa, duração e sensação. Clique em **Gerar áudio** no rodapé. Se aparecerem zero gravações, confira a pasta do acervo e clique em **Reindexar**.

![Diretor de som](4%20-%20Documentacao/Analise.png)

## Instalar ou usar o portátil

- **Instalador.** Baixe e execute `Bruma-Studio-v3.13.0-x64.exe`. A instalação padrão fica em `%LOCALAPPDATA%\Programs\Bruma Studio`.
- **Portátil.** Baixe `Bruma-Studio-v3.13.0-portatil.zip`, extraia o ZIP inteiro para uma pasta em que você possa gravar arquivos e abra `Bruma Studio.exe`. Mantenha os arquivos extraídos juntos.
- Os dois pacotes incluem Bruma Studio, Bruma-MCP, Bruma-Chuva e FFmpeg. O Windows precisa do **Microsoft Edge WebView2 Runtime**. O arquivo `SHA256.txt` da release permite verificar os downloads com `Get-FileHash`.
- O ZIP **Source code** gerado pelo GitHub é destinado à compilação. Para abrir o aplicativo diretamente, use o instalador ou o ZIP portátil da release.

## Primeira sessão

1. Em **Acervo**, aponte para suas pastas de gravações e clique em **Indexar acervo**.
2. Em **Novo projeto**, escolha a duração e uma sensação. Se quiser usar uma imagem, solte-a na área de prévia e revise o título e a narrativa sugeridos. **Local · sem envio** mantém a imagem no computador.
3. Clique em **Gerar áudio** e acompanhe a composição no **Diretor de som**. O editor abre quando a sessão estiver pronta.
4. Edite as faixas, apare ou mova clipes, ajuste o ganho e confira os pontos de escuta no **Relatório**.
5. Em **Exportar**, ouça a prévia, escolha o destino e selecione **Todos**, **Master WAV** ou **MP3 + AAC**. Clique em **Enviar ao Encoder** e acompanhe a tarefa na janela do Bruma Encoder.

## O que está incluído

| Área | Recursos |
| --- | --- |
| Composição | Seis presets de sensação, imagem de referência, sugestão de título e narrativa, prioridades do acervo e direção local |
| Edição | Timeline multifaixa, formas de onda L/R quando disponíveis, transporte, ganho, mudo e solo, inspetor, limpeza, nivelamento e novas variações |
| Auditoria | Relatórios JSON e Markdown com camadas, comparação com o histórico local, pontos de escuta, QA e medição da exportação |
| Entrega | WAV RF64 até 24 bits, MP3 e AAC, capítulos do YouTube e sessão Adobe Audition com arquivos de áudio |
| Ajustes | Tema Windows, claro ou escuro, saída de áudio, armazenamento, acervo, provedores de IA e MCP |

## Backup antes de apagar a cópia local

Você pode baixar e usar o Bruma novamente pela release. Para recuperar seu ambiente de trabalho, faça backup com o aplicativo fechado.

- **Projetos, configurações, histórico e cache.** Copie `Dados-v1`, normalmente ao lado de `Bruma Studio.exe`. Se usa `BRUMA_DATA_DIR`, copie a pasta indicada por essa variável.
- **Gravações de origem e arquivos externos.** Preserve o acervo Pond5 ou outras bibliotecas, imagens e exportações salvas fora de `Dados-v1`. Ao mudar os caminhos, reconfira o acervo e reindexe as gravações no Bruma.
- **Credenciais e MCP.** As chaves opcionais ficam no Gerenciador de Credenciais do Windows. Em outro computador, talvez seja preciso autenticar novamente os provedores, configurar as chaves e ajustar os caminhos do MCP.

A release distribui o aplicativo e seus componentes. Seus dados pessoais e seu acervo ficam nas suas próprias pastas.

## Motor local, IA e MCP

A composição pode funcionar com o motor interno. Provedores externos dependem de instalação, conta ou credenciais próprias. Para integrar o Bruma a um cliente MCP, use `Bruma-MCP.exe` e configure o caminho do executável no cliente. O servidor usa a pasta de dados ao lado do binário ou a pasta indicada por `--data-dir`. [Configuração de IA e MCP](4%20-%20Documentacao/Guia.md#mcp-e-direção-externa)

## Código-fonte e atualizações

O repositório contém a interface React, o aplicativo desktop Tauri, o motor Rust, a ponte MCP, os prompts, os lockfiles, os recursos visuais e os scripts de empacotamento usados nesta versão.

| Pasta | Conteúdo |
| --- | --- |
| [ui](ui) | Interface React e testes de edição |
| [src-tauri](src-tauri) | Aplicativo Windows e integração nativa |
| [engine](engine) | Composição, edição, reprodução e exportação |
| [mcp-bridge](mcp-bridge) | Servidor MCP |
| [config](config) e [prompts](prompts) | Configuração e orientação da IA |
| [vendor](vendor) | Dependências locais, incluindo CPAL |
| [scripts](scripts), [Build.ps1](Build.ps1) e [installer.nsi](installer.nsi) | Ferramentas, compilação e instalação |
| [4 - Documentacao](4%20-%20Documentacao) | Guia, dossiê técnico, capturas, novidades e validação |
| [5 - Identidade visual](5%20-%20Identidade%20visual) | Ícone e arquivos visuais |

Para compilar no Windows, use PowerShell 7, Node.js com npm, Rust MSVC, Visual Studio Build Tools com C++, WebView2, NSIS 3 e uma distribuição do FFmpeg. O script espera `bin\ffmpeg.exe`, `LICENSE` e `README.txt` na raiz indicada pelo parâmetro `-Ffmpeg`.

```powershell
git clone https://github.com/matheussxzz/bruma-studio.git
Set-Location bruma-studio
./Build.ps1 -Ffmpeg 'C:\ffmpeg'
cargo test --release --workspace --no-fail-fast
```

O script instala as dependências de interface pelo lockfile, compila os binários e gera o instalador, ZIP e hashes em `out/`. Você também pode indicar em `-Ffmpeg` a pasta `ffmpeg` extraída do portátil. Para lançar uma atualização, trabalhe em uma branch nova, sincronize as versões do Cargo, Tauri, npm e instalador e teste com uma cópia de `Dados-v1`. [Instruções técnicas de compilação](DESENVOLVIMENTO.md)
