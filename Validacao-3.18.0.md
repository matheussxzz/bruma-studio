# Bruma Studio v3.18.0: validação

Feita sobre a 3.17.0. Corrige a base da chuva, que voltava a gravações já reprovadas por repetição.

## Causa
A busca da base traz 24 gravações. Quando todas as que servem já tinham reprovado, o motor reaproveitava uma delas em vez de olhar o resto do acervo.

## Validado
- Motor: 196 testes sem falhas e 2 ignorados. Aplicativo: 29 e 9 ignorados. MCP: 4. Interface: 46 (40 em ui e 6 em scripts).
- Teste novo `rejected_base_is_replaced_from_the_whole_library`: falha no código da 3.17.0 e passa nesta.
- Acervo real, em cópias, com o histórico de 29/12/2026: 22 cenas (16 de carro) recompostas em 10 minutos. A 3.18.0 aprovou todas. A 3.17.0 recusou 2 de 21, uma de carro e uma de asfalto; a outra não terminou por limite de tempo.
- Pacote: versão, MCP com 17 ferramentas, ZIP e hashes.
- Instalação real sobre a 3.17.0: programas idênticos ao pacote e Dados-v1 sem nenhuma alteração.
- Janela instalada, com cópia dos dados: a cena de carro que a 3.17.0 recusava foi composta em 17 segundos.

## Não verificado
- Audição humana e exportação.
- Laboratório de 30 casos da 3.17.0 não foi repetido.
