# Bruma Studio v3.10.0: análise de vídeo e validação

## Analisar vídeo
- Em Novo projeto, o botão **Analisar vídeo** (ou arrastar e soltar) aceita um vídeo de até 15 segundos. Acima disso, o Bruma recusa e informa a duração.
- O Bruma tira 9 quadros do vídeo, mede os clarões (relâmpagos) e manda à IA uma única imagem com os quadros em ordem. O vídeo inteiro não é enviado, e o som dele é ignorado.
- A IA devolve título, narrativa em atos e, se pedido, o mapa de camadas, para a duração do projeto.
- Um quadro único vira a capa do projeto. A grade de quadros só é usada na análise.

## Correções
- **Preferências do canal.** A assinatura do canal (por exemplo, "chuva na janela") ia à IA como se descrevesse a cena. Agora vai identificada como preferência geral, e a superfície da chuva vem da cena.
- **Mapa recusado.** Uma camada sem o campo de automação invalidava o mapa inteiro. Agora é aceita como camada sem automação.
- **"Não encontrei um arranjo com reuso aceitável".** Nas novas tentativas, as camadas da narrativa voltavam a usar gravações já reprovadas. Agora elas deixam de servir de reforço e, a partir da quarta tentativa, uma camada que só tenha gravação reprovada fica de fora. O limite de 25% não mudou.
- **Trovões demais.** Quando a IA dava horários exatos ("cinco ocorrências em 00:34:00, 01:46:00..."), os números viravam quantidade por hora: 5 pedidos geraram 135. Agora os eventos caem nos horários pedidos, e "uma vez nesta janela" é uma vez.

## Validação
- Motor: 134 testes sem falhas e 2 ignorados. Aplicativo: 20 e 8 ignorados. MCP: 4. Interface: 15. Os ignorados dependem de contas de IA, vídeos ou projetos reais.
- Vídeos reais: MP4 de 8 s, ProRes de 12,6 s e trecho de celular de 14 s aceitos; 60 s e 254 s recusados. Arquivo corrompido e só áudio recusados.
- Fluxo completo no aplicativo, com dados de teste e o Codex: vídeo, narrativa, mapa de camadas e áudio de 10 horas montado, com base de telhado.
- Três projetos reais (carro, asfalto e telhado) recompostos em cópia: base correta e originalidade aprovada.

## Não verificado
- Não houve audição humana nem exportação nesta versão.
- Análise de vídeo pelo Claude (login expirado neste computador) e pelo Qwen local.
