# Bruma Studio v3.16.0: validação

Parte da 3.14.0. A 3.15.0, feita em outra pasta, corrige o registro do histórico quando a exportação termina com o catálogo ocupado. Essa correção não está aqui.

## Validado
- Motor: 194 testes sem falhas e 2 ignorados. Aplicativo: 29 e 9 ignorados. MCP: 4. Interface: 40.
- Projeto "Durma com chuva moderada e contínua no teto do carro", refeito em cópias, com o histórico do momento da recusa. A 3.14.0 recusa após 6 tentativas. A 3.16.0 aprova na 2ª, com a camada das gotas e 23,0% de repetição (limite 25%).
- Outros seis projetos (telhado, janela, barraca, asfalto e dois de carro), com o acervo real: todos aprovados nas duas versões.
- Em quatro projetos conferidos, nenhuma gravação aparece em duas faixas.
- Depois de uma recusa, continuar troca a gravação reprovada (teste automático).

## Não verificado
- Audição humana.
- A mensagem nova de recusa com um projeto real: nenhum foi recusado.
- Exportação pelo Encoder e instalação desta versão.
- Compilação no Linux.
