# Plugins de efeito: avaliação (3.14.0)

**Conclusão:** não hospedar CLAP/VST3 agora. Se faltar algum timbre, portar efeitos pequenos do Airwindows, um de cada vez.

| Caminho | A favor | Contra | Decisão |
|---|---|---|---|
| Hospedar CLAP com `clack` | Acesso a plugins gratuitos | Biblioteca ainda jovem; um plugin com defeito derruba o Studio e o Encoder; exige janela, estado salvo e busca de plugins | Não agora |
| Hospedar VST3 | Catálogo maior | Tudo do CLAP, mais uma ligação em C++ | Não |
| `nih-plug` | Escrito em Rust | Serve para **criar** plugins, não para hospedar | Não se aplica |
| Portar do Airwindows | Código pequeno e licença MIT; roda no mesmo motor, com o mesmo resultado na prévia e no arquivo final | Cada efeito precisa de teste e escuta | Primeiro caminho, sob demanda |
| Dragonfly Reverb | Bom reverb | Licença GPL: copiar o código obrigaria o Bruma inteiro a seguir a GPL | Não copiar |

## Por que não hospedar

O Encoder divide a exportação em trechos paralelos. Um plugin guarda estado próprio entre os blocos, então cada trecho soaria diferente na emenda; seria preciso exportar em sequência, muito mais devagar. O projeto também dependeria de o mesmo plugin estar instalado para abrir igual.

## Se for portar

Ordem sugerida: Air (brilho), Density (corpo), Console (soma). Reverb, calor analógico e limitador já existem no motor. Mantenha o aviso da licença MIT junto do código, processe em 64 bits e teste a emenda entre blocos e o pico máximo. Confira as licenças no repositório de origem antes de copiar.
