# Bruma Studio v3.13.0: validação

## Validado
- Motor: 184 testes sem falhas e 2 ignorados. Aplicativo: 29 e 9 ignorados. MCP: 4. Interface: 25.
- Contraste das telas principais, menus e diálogos, nos temas claro e escuro: nenhum texto ativo abaixo de 4,5:1.
- Atalhos, duplicar, desfazer, Nivelar e indexação no aplicativo aberto, com uma cópia de dados reais.
- Histórico de originalidade recuperado de três formas numa cópia: pela cópia protegida, pelo backup e pelos projetos.
- Instalador extraído em modo portátil: arquivos idênticos aos do ZIP. O programa abriu um projeto, e o MCP respondeu como 3.13.0.

## Não verificado
- Audição humana.
- Exportação completa de 8 a 11 horas.
- Atualização por cima de uma versão já instalada.
- Nova variação completa com o acervo real; a regra tem testes automáticos.
- Modo agente com o LOFTPIX STUDIO nesta versão.

## Compatibilidade
- Backups `.brumamemory` criados na 3.13.0 não abrem na 3.12.0 ou anterior.
- Quem usa a IA local precisa informar a pasta na variável `BRUMA_IA_LOCAL`.
- Projetos antigos exportados de novo podem soar diferentes: reverb, Calor Analógico e alguns pontos de emenda mudaram.
