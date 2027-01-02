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

- **Modo agente.** O LOFTPIX STUDIO (ou outro programa) pode pedir um áudio completo ao Bruma: ele lê a imagem do vídeo, escreve o título e a narrativa, monta as camadas e exporta o MP3 pelo Encoder. O projeto aparece na lista do Bruma, no canal certo, e pode ser editado como qualquer outro. A janela aberta e o projeto em edição não são alterados.
- A conexão usa o contrato de PROTOCOLO-AGENTE.md e o arquivo `bruma-agente.json`, que fica ao lado do programa e acompanha as atualizações.

## Novidades da 3.10.0

- **Analisar vídeo.** Em Novo projeto, clique em Analisar vídeo ou solte um arquivo de até 15 segundos (MP4, MOV, M4V, WebM, MKV ou AVI). A IA da imagem recebe nove quadros em ordem, lê o que se move e escreve o título e a narrativa sonora. A narrativa cobre a duração do projeto, não só a do vídeo. Um quadro do vídeo vira a capa. Ver quadros abre o que a IA recebeu.
- O áudio do vídeo não é usado. A opção Local · sem envio lê só as cores: para o movimento, escolha uma IA com visão. Provedores externos recebem os quadros, não o arquivo de vídeo.

## Novidades da 3.9.0

- **Base da chuva.** Em Novo projeto, escolha onde a chuva bate ou deixe em Automática. Ouvir e escolher toca as gravações do acervo e permite fixar uma. A escolha vence o título e a imagem.
- **Copiar na timeline.** Segure Alt e arraste o clipe, use Ctrl+D ou clique em Repetir… O botão direito no clipe copia, cola, repete, muda o volume e exclui.
- **Sugestões.** Em + Nova, ouça e adicione ideias do acervo para a cena. Pedir ideias à IA usa o modelo do Chat.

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
