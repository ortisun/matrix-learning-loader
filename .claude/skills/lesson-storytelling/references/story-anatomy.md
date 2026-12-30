# Anatomy of a story

> Superseded with the older arc: new lessons follow the discovery form in [SKILL.md](../SKILL.md) and carry no invented characters. Kept for lessons still in the older form.


The first story of the CKA pilot (`rolling-updates-and-rollbacks-r3.pt-BR.json`, *A sexta-feira da tag que não existia*), with each beat marked. Use it as the pattern, not as text to copy.

| Beat | Text in the pilot | Why it is there |
|---|---|---|
| Person, role, moment, stakes | "Sexta-feira, 18h. Ana é SRE de uma startup de venda de ingressos, e a pré-venda de um show grande abre às 20h." | Two hours to the deadline makes every later decision tense and concrete. |
| The action | `kubectl set image deployment/checkout checkout=…:4.21` and `rollout status --timeout=2m` | The learner sees the exact command and can spot the typo later. |
| What they see first | The `kubectl get pods` output: three old Pods `Running`, two new in `ImagePullBackOff` | The symptom as the tool shows it, not as a summary. |
| The wrong first reading | "O primeiro reflexo é o pânico: 'derrubei o checkout'." | The misconception most learners share. |
| The evidence | `maxSurge` 25% of 4 → 1, `maxUnavailable` 25% of 4 → 1; floor 4 − 1 = 3, ceiling 4 + 1 = 5 | The arithmetic from the mechanism section, now explaining a real screen. |
| A second fact the learner did not expect | `rollout status` gave up, the rollout keeps trying; `ProgressDeadlineExceeded` only changes a condition | Corrects a second misconception without a lecture. |
| The fix, with the rejected alternative | `rollout history --revision=7`, then `undo --to-revision=7`, because two plain `undo` toggle back to the broken version | A decision, not just a command. |
| The aftershock | Monday: `kubectl apply -f checkout.yaml` from Git reverts the fix | What the fix did not cover; where production experience shows. |
| What changed afterwards | The runbook: after an imperative fix, the first commit makes Git agree with the cluster | Turns the incident into a practice. |
| The lesson | **A estratégia padrão protegeu o serviço, mas o rollback e a fonte da verdade são responsabilidade sua.** | One sentence the story earned; the summary repeats it. |

## The same beats in other fields

- **CNPI, renda fixa.** Renata, analista de uma gestora, compra uma debênture prefixada às vésperas de uma alta da Selic. Primeiro ela vê a cota cair; a leitura errada é "o emissor piorou". A evidência é a marcação a mercado: preço = soma dos fluxos descontados à nova taxa, com os números. A correção é distinguir risco de mercado de risco de crédito; o tremor seguinte é o cliente que resgata no pior momento. Lição: **quem carrega até o vencimento recebe a taxa contratada; quem sai antes recebe o preço do dia.**
- **Concurso, direito administrativo.** Um servidor de uma prefeitura assina a dispensa de licitação de um contrato emergencial. A leitura errada é "emergência dispensa tudo". A evidência é o artigo da lei citado na fonte, com seus limites de prazo e justificativa. Lição: a dispensa existe, mas exige motivação e prazo, e o tribunal de contas cobra ambos.
- **AWS.** Uma equipe paga uma conta inesperada de transferência de dados. A leitura errada é "o S3 é caro". A evidência é o Cost Explorer agrupado por tipo de uso, que mostra a saída para a internet. Lição: armazenamento e transferência são cobrados separadamente.

Each example keeps the facts to what the lesson's sources state; check rates, articles and prices against them before writing the numbers.
