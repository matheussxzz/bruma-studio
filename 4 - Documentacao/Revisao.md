# Bruma Studio v2.10.0 · Revisão de produto

12 de dezembro de 2026 · [Testes e capturas](Validacao.md) · [Guia](Guia.md)

## 1. Objetivo

Sair de uma imagem ou ideia de chuva, ouvir uma composição coerente e ajustar o que importa sem perder a sessão original. O Início, o formulário e o Diretor devem parecer partes da mesma ferramenta e continuar respondendo enquanto o motor trabalha.

## 2. Prioridades, em ordem de impacto

1. **Evitar perda de edição.** O primeiro clipe da camada podia virar alvo de um comando depois de um clique no vazio. Agora a exclusão exige seleção. A troca de sessão limpa o estado do editor.
2. **Proteger o original ao variar.** Uma variação tem arquivo de edição, semente e histórico próprios. Para editar a montagem manual original, reabra a sessão de origem.
3. **Conservar a intenção sonora.** A primeira tentativa da variação já busca gravações livres alternativas. As prioridades explícitas e as janelas de origem continuam valendo. Uma cena de janela ou lona sem indicação de veículo acrescenta a restrição de carro à descrição enviada ao motor.
4. **Dar controle durante a espera.** Criação e variação exibem o mesmo Diretor. O cancelamento espera o motor parar e descarta a tentativa provisória. O salvamento final conclui a operação.
5. **Diminuir o trabalho visual.** O Início carrega capas sob demanda. A cena do formulário usa uma camada animada separada. A timeline observa os dados necessários à edição.

## 3. Lacunas

- **Faltava** acompanhar e cancelar uma variação pelo mesmo painel da composição. O painel atende aos dois fluxos.
- **Parecia garantido** que trocar a semente bastava para trocar os sons. O catálogo, as prioridades e as gravações obrigatórias limitam o resultado. A auditoria mede reuso e distância entre versões.
- **Precisava melhorar** o controle de clipes e a recuperação após cancelar. O corte seleciona o lado direito e o formulário permanece disponível ao cancelar na mesma sessão.
- **Pontos cegos** incluem a privacidade da análise externa, a cadência de quadros efetivamente apresentados e a qualidade percebida durante dez horas. A análise automática externa passou a exigir ativação por modelo. As medições e limites estão na validação.

## 4. Cinco caminhos considerados

| Caminho | Decisão |
| --- | --- |
| Integrar os três modelos visuais ao fluxo atual | Escolhido. Permite usar o catálogo, a prévia, os eventos e os projetos existentes. |
| Substituir o editor inteiro | A migração ampliaria o risco para sessões já salvas. Foi preservado o formato atual. |
| Criar um assistente de várias páginas | A divisão dificultaria comparar a narrativa, a sensação e a duração. Esses elementos permanecem juntos. |
| Gerar um lote automático de versões | O custo de leitura e montagem se multiplicaria. Cada nova versão continua sendo uma escolha do usuário. |
| Manter um modo simples e outro avançado | Dois editores duplicariam ações. A barra contextual oferece os atalhos no ponto de edição e o mixer continua separado. |

## 5. Simplificações verificáveis

| Medida | v2.9.0 | v2.10.0 |
| --- | --- | --- |
| Cartões no Início | Todos os recentes recebidos | Até 6, com o restante na biblioteca |
| Exemplos no formulário | 0 | 3 |
| Fluxos com o painel do Diretor | 1 | 2 |
| Funções internas sem uso identificadas no motor | 3 | 0 das 3 |
| Novos testes específicos de edição em ui/tests/multitrack.test.mjs | 0 | 8 |

O conjunto de 19 arquivos de implementação teve 466 linhas acrescentadas e 178 removidas. A simplificação se concentra nas ações do usuário e no reaproveitamento do painel. O volume total de código cresceu.

## 6. Evidências

Os três HTMLs enviados e as duas capturas orientaram a comparação. A implementação usa os dados e os tempos do aplicativo. O [relatório de validação](Validacao.md) separa o que foi exercitado, as medições, os avisos e o que ficou fora do ensaio.

## 7. Escopo confirmado

A revisão cobre o programa para Windows. A versão anterior permanece em pasta própria. Não há decisão pendente para usar a versão portátil.
