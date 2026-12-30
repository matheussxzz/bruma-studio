# Bruma Studio v3.19.0: validação

Feita sobre a 3.18.0. Corrige o volume abaixo do alvo e os trovões pedidos por texto.

## Causas
- O ganho final parava em 25 dB. Gravações de dentro do carro, muito baixas, precisavam de quase 30.
- Sem quantidade, a conta era de um trovão a cada 25 minutos. O número escrito no pedido era ignorado pelo motor local.
- O volume do trovão pedido por texto era fixo e não considerava a base.
- Pedir para diminuir uma camada inexistente criava essa camada.

## Validado
- Motor: 196 testes sem falhas e 2 ignorados. Aplicativo: 29 e 9 ignorados. MCP: 4. Interface: 46 (40 em ui e 6 em scripts).
- Verificações novas em `v5_chat_plan_edits_finished_audio`: quantidade, espaçamento, volume abaixo da base, "diminuir" sem criar camada e ganho perto de 30 dB.
- Projetos reais de 10 minutos, em cópias: base de carro de -22,0 para -19,7 LUFS (alvo -19,5), com 4 trovões; trecho com trovão a no máximo 2,3 dB do trecho anterior, contra 8,5 no trovão antigo. Telhado: ganho igual ao da 3.18.0 (10,8 dB).
- Instalação real sobre a 3.18.0: programas idênticos ao pacote e Dados-v1 sem nenhuma alteração.
- Programa instalado, com cópia dos dados: pedido de 3 trovões atendido em 10 segundos e MP3 de 10 minutos exportado com -18,9 LUFS.

## Não verificado
- Audição humana, inclusive de chiado com ganho acima de 25 dB.
- Exportação de várias horas.
- Trovões criados antes desta versão mantêm o volume antigo.
