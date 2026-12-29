# Bruma Studio v3.15.0: validação

Criada a partir da 3.14.0 e validada no laboratório da Missão 02. Não foi aberta nem instalada durante a validação.

## O que mudou

- `engine/src/memory.rs`: `publish_export` guarda um recibo em `CreativeMemory/*.publication` antes de publicar. `channel_history` (toda auditoria) e a leitura da memória aplicam os recibos pendentes.
- `src-tauri/src/encoder.rs`: o Encoder publica por `publish_export`.
- `engine/src/creative.rs`: o aviso de bloqueio mostra duas casas.

## O que foi verificado

- Suíte original: 197 testes do motor, aplicativo, MCP e interface, sem falhas. 11 testes já vinham ignorados.
- Fila real do Encoder, sem janela: publicação que falha e catálogo ocupado são recuperados; a cópia idêntica volta a bloquear.
- Exportação completa em WAV, MP3 e M4A. Para a mesma mixagem, WAV idêntico ao da 3.13.0 e ao da 3.14.0.

## Limites conhecidos

- Se dois envios da mesma obra estiverem na fila, o primeiro falhar ao publicar e o segundo publicar, o recibo antigo é aplicado depois: os trechos se somam, mas a assinatura acústica volta a ser a do primeiro.
- Recibo ilegível fica na pasta e é ignorado.

## Não verificado

- Escuta humana, build no Linux, execução do instalador, abertura da janela e exportação de várias horas.
