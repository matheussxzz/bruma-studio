# Bruma Studio v1.2.0

O Bruma Studio cria e edita paisagens sonoras de chuva para Windows x64. Use suas gravações para compor sessões de uma a dez horas com camadas, variações ao longo do tempo e comparação com o histórico local.

[Baixar a v1.2.0](../../releases/tag/v1.2.0) · [Guia de uso](4%20-%20Documentacao/Guia.md) · [Novidades](4%20-%20Documentacao/Novidades.md) · [Validação](4%20-%20Documentacao/Validacao.md)

![Editor multifaixa do Bruma Studio](4%20-%20Documentacao/Estudio.png)

## Instalar ou usar o portátil

- **Instalador.** Baixe e execute `Bruma-Studio-v1.2.0-x64.exe`. A instalação padrão fica em `%LOCALAPPDATA%\Programs\Bruma Studio`.
- **Portátil.** Baixe `Bruma-Studio-v1.2.0-portatil.zip`, extraia o ZIP inteiro para uma pasta em que você possa gravar arquivos e abra `Bruma Studio.exe`. Mantenha os arquivos extraídos juntos.
- Os dois pacotes incluem Bruma Studio, Bruma-MCP, Bruma-Chuva e FFmpeg. O Windows precisa do **Microsoft Edge WebView2 Runtime**. O arquivo `SHA256.txt` da release permite verificar os downloads com `Get-FileHash`.
- O ZIP **Source code** gerado pelo GitHub é destinado à compilação. Para abrir o aplicativo diretamente, use o instalador ou o ZIP portátil da release.

## Primeira sessão

1. Em **Acervo**, aponte para suas pastas de gravações e clique em **Indexar acervo**.
2. Em **Novo projeto**, escolha a duração e uma sensação. Se quiser usar uma imagem, solte-a na área de prévia e revise o título e a narrativa sugeridos. **Local · sem envio** mantém a imagem no computador.
3. Clique em **Gerar áudio** e acompanhe a composição no **Diretor de som**. O editor abre quando a sessão estiver pronta.
4. Edite as faixas, apare ou mova clipes, ajuste o ganho e confira os pontos de escuta no **Relatório**.
5. Em **Exportar**, ouça a prévia, escolha o destino e selecione **Todos**, **Master WAV** ou **MP3 + AAC**.

## O que está incluído

| Área | Recursos |
| --- | --- |
| Composição | Seis presets de sensação, imagem de referência, sugestão de título e narrativa, prioridades do acervo e direção local |
| Edição | Timeline multifaixa, formas de onda L/R quando disponíveis, transporte, ganho, mudo e solo, inspetor, limpeza, nivelamento e novas variações |
| Auditoria | Relatórios JSON e Markdown com camadas, comparação com o histórico local, pontos de escuta, QA e medição da exportação |
| Entrega | WAV RF64 até 24 bits, MP3 e AAC, capítulos do YouTube e sessão Adobe Audition com arquivos de áudio |
| Ajustes | Tema Windows, claro ou escuro, saída de áudio, armazenamento, acervo, provedores de IA e MCP |

## Backup antes de apagar a cópia local

Você pode baixar e usar o Bruma novamente pela release. Para recuperar seu ambiente de trabalho, faça backup com o aplicativo fechado.

- **Projetos, configurações, histórico e cache.** Copie `Dados-v1`, normalmente ao lado de `Bruma Studio.exe`. Se usa `BRUMA_DATA_DIR`, copie a pasta indicada por essa variável.
- **Gravações de origem e arquivos externos.** Preserve o acervo Pond5 ou outras bibliotecas, imagens e exportações salvas fora de `Dados-v1`. Ao mudar os caminhos, reconfira o acervo e reindexe as gravações no Bruma.
- **Credenciais e MCP.** As chaves opcionais ficam no Gerenciador de Credenciais do Windows. Em outro computador, talvez seja preciso autenticar novamente os provedores, configurar as chaves e ajustar os caminhos do MCP.

A release distribui o aplicativo e seus componentes. Seus dados pessoais e seu acervo ficam nas suas próprias pastas.

## Motor local, IA e MCP

A composição pode funcionar com o motor interno. Provedores externos dependem de instalação, conta ou credenciais próprias. Para integrar o Bruma a um cliente MCP, use `Bruma-MCP.exe` e configure o caminho do executável no cliente. O servidor usa a pasta de dados ao lado do binário ou a pasta indicada por `--data-dir`. [Configuração de IA e MCP](4%20-%20Documentacao/Guia.md#mcp-e-direção-externa)

## Código-fonte e atualizações

O repositório contém a interface React, o aplicativo desktop Tauri, o motor Rust, a ponte MCP, os prompts, os lockfiles, os recursos visuais e os scripts de empacotamento usados nesta versão.

| Pasta | Conteúdo |
| --- | --- |
| [3 - Codigo-fonte](3%20-%20Codigo-fonte) | Aplicativo, motor, interface, MCP e receitas de compilação |
| [4 - Documentacao](4%20-%20Documentacao) | Guia, dossiê técnico, capturas, novidades e validação |
| [5 - Identidade visual](5%20-%20Identidade%20visual) | Ícone e arquivos visuais |

Para compilar no Windows, use PowerShell 7, Node.js com npm, Rust MSVC, Visual Studio Build Tools com C++, WebView2, NSIS 3 e uma distribuição do FFmpeg. O script espera `bin\ffmpeg.exe`, `LICENSE` e `README.txt` na raiz indicada pelo parâmetro `-Ffmpeg`.

```powershell
git clone https://github.com/matheussxzz/bruma-studio.git
Set-Location 'bruma-studio/3 - Codigo-fonte'
./Build.ps1 -Ffmpeg 'C:\ffmpeg'
cargo test --release --workspace --no-fail-fast
```

O script instala as dependências de interface pelo lockfile, compila os binários e gera instalador, ZIP e hashes. Para lançar uma atualização, trabalhe em uma branch nova, sincronize as versões do Cargo, Tauri, npm e instalador e teste com uma cópia de `Dados-v1`. A tag `v1.2.0` fixa o código da release. [Instruções técnicas de compilação](3%20-%20Codigo-fonte/README.md)
