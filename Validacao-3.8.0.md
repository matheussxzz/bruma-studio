# Bruma Studio v3.8.0: diagnóstico e validação

Diagnóstico feito sobre a 3.7.0 com cópias dos bancos e de 29 projetos reais. Nenhum projeto, banco ou versão anterior foi alterado.

## Erros encontrados na 3.7.0 e corrigidos

### Interpretação da cena
- Seis projetos com "trovões" no título saíam com o trovão **proibido**. O texto "sem encobrir a água" proibia a água, e "ondas lentas" virava mar.
- Janela e carro eram lidos como cena ao ar livre. "Telhado de metal da cabana" era lido como janela.
- O texto interno do rodízio do canal ("Variar as tomadas mais frequentes de…") era lido como pedido de sons.
- Pedidos em espanhol ("sin viento", "lluvia fuerte") não eram entendidos por inteiro.
- Agora a leitura usa palavras inteiras, sabe o que foi negado e segue a ordem título, lugar e texto.

### Composição
- Desde 18/12, no modo Individual, os cinco atos da narrativa **não viravam camadas**, porque o mapa da IA passou a ser opcional. O áudio saía com o mesmo modelo genérico em todos os vídeos. Agora o próprio motor transforma "Perto" e "Ao fundo" em camadas com horário, lado, distância e volume.
- Uma gravação escolhida automaticamente que conflitasse com a cena derrubava a composição. Agora o curador troca essa gravação. Só a gravação protegida por você continua gerando aviso.
- Quando o Auditor reprovava por repetição, o novo take sorteava tudo de novo e podia repetir a mesma gravação. Agora ele evita as que causaram a reprovação.
- O trovão pedido no texto entra mesmo em sensações calmas, raro e baixo. Não repete a mesma gravação em seguida, mantém o ataque e some aos poucos.
- Vento e floresta só entram quando a cena pede ou, no caso do vento, quando o ouvinte está ao ar livre.
- Um evento alto deixava todos os outros eventos quase mudos. O limite agora vale para cada evento.
- Na primeira vez que uma gravação era usada, o volume dela saía errado em até 16 dB, porque o motor usava a medida rápida da indexação. Agora vale a medida da análise completa. No acervo atual, 351 das 551 gravações ainda não tinham essa análise.
- A superfície do título manda. Numa cabana de telhado metálico, a base não usa mais uma gravação de janela só porque a narrativa cita o vidro.
- O movimento espacial podia saltar de um lado ao outro. Os pontos do caminho agora têm espaçamento mínimo.

### Dados e empacotamento
- Cada programa (Studio, Encoder e MCP) usa o próprio arquivo temporário. A gravação vai ao disco antes da troca e tenta de novo quando o antivírus ou o Drive segura o arquivo.
- O histórico de originalidade troca inteiro ou não troca. Antes, uma queda no meio deixava o registro pela metade.
- O `Build.ps1` funciona no PowerShell 5.1 e encontra o NSIS em pastas com número de versão.

## Desempenho
Com uma tentativa nas duas versões, na mesma cena e em cópia nova, a composição caiu de **35,9 s para 18,8 s**. A exportação não foi alterada.

- O nivelador mede as 36 janelas da noite em quatro partes ao mesmo tempo: 4,4 s para 1,3 s, com resultado idêntico.
- A análise das gravações novas também roda em paralelo: cerca de 8,5 s para 4 s.
- Menos tentativas reprovadas pelo Auditor.

## Interface
Em Novo projeto, o bloco **O que vai tocar** mostra, enquanto você escreve, os sons pedidos, os sons proibidos e cada camada com horário e distância. Ele usa o mesmo código e o mesmo texto da composição, com as preferências do canal. Os atos podem vir da IA ou ser digitados à mão.

## Comparação com projetos reais

| Projeto | 3.7.0 | 3.8.0 |
|---|---|---|
| Chuva fraca no vidro do carro (22/12) | 6 tentativas, 58 s, sem o trovão pedido, seis faixas genéricas | 2 tentativas, 35 s, quatro camadas da narrativa, com trovão |
| Chuva constante no vidro do carro (21/12) | Erro, não compunha | 2 tentativas, 16 s, quatro camadas da narrativa |
| Chuva forte no asfalto (18/12) | 2 tentativas, 33 s, base rotulada "Chuva no Telhado", com riacho e vento | 1 tentativa, 14 s, base "Chuva Natural", quatro camadas da narrativa |

Cada versão partiu de uma cópia nova dos dados e recompôs os três projetos na mesma ordem. A 3.7.0 rodou primeiro, então parte do ganho de tempo desta tabela vem de arquivos já lidos pelo Windows. A medida da seção Desempenho não tem essa vantagem: nela a 3.8.0 rodou antes.

## Testes
Motor, aplicativo, ponte MCP e edição passaram sem falhas. Nove testes que dependem de contas de IA ou de projeto real continuam ignorados, como na 3.7.0.

## O que não foi verificado
- O aplicativo 3.8.0 não foi aberto nem instalado, porque o Bruma estava em uso. A interface foi conferida no navegador, com dados simulados.
- Não houve exportação de 10 horas nem audição humana. A conferência usou medidas de volume, emenda, fase e repetição.

## Próximas melhorias de nível profissional
1. **Audição A/B** entre 3.7.0 e 3.8.0. Comece pelo projeto do vidro do carro de 22/12: as gravações são muito baixas e o ganho final pode realçar chiado.
2. **Mais gravações nas superfícies mais usadas.** Vidro de carro e asfalto chegam perto do limite de 25% de repetição.
3. **Editar o mapa na prévia:** arrastar, silenciar e trocar camada antes de gerar.
4. **Assinatura digital do instalador**, para o Windows não mostrar o aviso de editor desconhecido.
5. **Conversão das gravações longas.** Preparar um arquivo de 200 MB leva até 9 s e é hoje a maior parte do tempo na primeira composição.
6. **MCP dos assistentes.** O atalho `bruma-studio` usado pelos assistentes ainda aponta para o executável da v1.0.0 e não recebe estas correções.
