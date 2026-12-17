# Bruma Studio e Bruma Encoder 3.4.0

## O que mudou

- Canais com busca por nome e grupo, identificação por cor, criação rápida e perfis sonoros nos temas claro e escuro.
- Vínculos de projetos e histórico paginados. A lista de projetos consulta os vínculos em lote.
- Validação de nomes repetidos, atualização das comparações ao mudar de canal e descarte da revisão pendente do perfil anterior.
- Direção Multi-IA incluída desde a versão local 3.3.0. A participação do Antigravity usa a importação manual da resposta.
- O instalador do Studio inclui o Encoder. O ZIP do Encoder também está disponível separadamente.

## Verificação

Passaram 128 testes do motor, 15 do aplicativo, 4 do MCP e 11 da interface de edição. Nove testes Rust ficaram ignorados. Testes da interface Windows com dados temporários cobriram criação, nome duplicado, busca sem acento, seleção, identidade, navegação, temas e abertura da fila do Encoder. Os pacotes foram verificados com 7-Zip e SHA-256. A validação não incluiu uma exportação integral de dez horas.

## Atualização

Feche o Studio e o Encoder antes de executar o instalador. Mantenha a pasta Dados-v1 e faça uma cópia antes de migrar. O código-fonte não inclui dados pessoais da instalação, mídias do acervo ou credenciais.
