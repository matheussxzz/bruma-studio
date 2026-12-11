# Bruma Studio v1.2.0

Escolha o instalador ou a pasta portátil. No primeiro caso os executáveis ficam em %LOCALAPPDATA%\Programs\Bruma Studio. No segundo, mantenha todos os arquivos da pasta juntos. O Windows precisa do WebView2. O instalador cria atalhos, e o desinstalador preserva Dados-v1. Cada cópia tem seus próprios projetos, histórico e configurações.

## Primeira composição

1. Abra Acervo e confira a pasta Pond5. Clique em Indexar acervo. O Drive pode precisar baixar dados durante a primeira leitura. A biblioteca original permanece externa. Para incluir novas gravações, use Adicionar pasta e aguarde a indexação.
2. Clique em uma das quatro cenas ou em Novo projeto. Os cartões preenchem título, sensação e orientação sonora. Ajuste a descrição e escolha de 60 a 600 minutos. Escolha a IA da imagem antes de arrastar uma foto. Para manter a foto no computador, use Local · sem envio. O loop pode usar os três ou cinco minutos finais.
3. A direção local seleciona e combina gravações usando o perfil, os trechos disponíveis e o histórico desta cópia. A pontuação de semelhança compara projetos anteriores. Não é uma garantia de exclusividade ou de ausência de reivindicações de direitos. Em acervos pequenos a composição pode pedir mais material.
4. Use Espaço para tocar ou pausar. Na timeline, selecione e mova clipes, arraste bordas para aparar e use o menu de contexto para cortes. M silencia e S isola. Clique em Inspetor para abrir ou recolher as ferramentas. Manual permite a edição detalhada. Diretor aceita comandos como “reduza o vento”. Equipe permite rodar etapas individuais. Relatório mostra o que foi feito.
5. Limpar som aplica parâmetros conservadores para remover estalos, reduzir subgraves, chiado e aspereza. Use Desfazer e Refazer para comparar. Nivelar usa medições da própria mixagem. Nova variação parte do projeto atual. Os ajustes são gravados no projeto.
6. Ctrl+E abre a exportação. Escolha WAV RF64 de 24 bits, MP3 de 320 kbps ou AAC em M4A. Acompanhe o espaço previsto e a calibração. Os capítulos ficam junto dos arquivos. Para o Audition, use Ctrl+Shift+S e mantenha a subpasta Audio junto do .sesx.

## MCP e direção externa

O Diretor e o chat começam locais. Em Ajustes escolha um provedor por função. Codex, Claude Code e Gemini CLI exigem instalação e autenticação próprias. O adaptador Gemini também verifica a chave configurada. Ao escolher um provedor externo, o pedido e o contexto da cena podem ser processados por ele. As chaves opcionais vão para o cofre do Windows. O app funciona sem esses serviços.

O botão de registro em Ajustes solicita confirmação. Para configurar só um host, use o exemplo abaixo no cliente compatível com mcpServers. Ajuste o caminho se instalar ou mover. O servidor usa Dados-v1 ao lado do próprio executável. Para apontar outra pasta passe --data-dir seguido do caminho. Não inicie o servidor por duplo clique para editar áudio.

```json
{"mcpServers":{"bruma-studio":{"command":"F:/Codex/Bruma Studio v1.2.0/2 - Programa portatil/Bruma-MCP.exe","args":[]}}}
```

Para Codex, a seção equivalente em config.toml é

```toml
[mcp_servers.bruma-studio]
command = "F:/Codex/Bruma Studio v1.2.0/2 - Programa portatil/Bruma-MCP.exe"
```

Abra o projeto no Bruma e peça ao host que use project_get_mix_summary. As 17 ferramentas incluem leitura de contexto, busca e análise de gravações, composição, alterações de camadas, variação, diagnóstico e relatório. As ferramentas de edição alteram o projeto ativo. Feche o programa antes de copiar Dados-v1 para backup. O cache e as exportações podem ocupar vários GB.


