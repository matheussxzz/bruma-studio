# Bruma Studio 3.0.0 • Creative Intelligence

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

