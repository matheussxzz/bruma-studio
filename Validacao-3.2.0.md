# Validação do Bruma Studio e Bruma Encoder 3.2.0

- Abertura dos dois executáveis instalados em perfil isolado no Windows x64. Conferência de versão, atalhos, MCP, ícones e integridade do instalador NSIS e do ZIP.
- Trocas no Novo projeto entre Qwen3-VL 4B, 2B, motor interno, Claude Code, Codex e Antigravity via MCP. A geração foi testada localmente com o 4B. A disponibilidade de serviços externos depende da instalação, do acesso e da conta do usuário.
- A análise local gerou título e narrativa em três parágrafos. Revise a interpretação dos materiais antes de gerar o áudio.
- Os 11 testes da interface em ui/tests passaram. O Encoder portátil usa o mesmo binário do instalador.
- A versão incorpora as melhorias de renderização e originalidade desenvolvidas na série 3.1. O teste integral de 10 horas foi realizado na 3.1.0. Não foi repetido na 3.2.0.
- Os pacotes não contêm projetos pessoais, modelos do Ollama, credenciais, histórico nem gravações do acervo.
