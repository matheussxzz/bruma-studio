# Bruma Studio 3.12.0 • Creative Intelligence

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
