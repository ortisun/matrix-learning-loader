# LFCS study package

Official curriculum verified on **2026-12-06**. LFCS competencies and exam format were checked on the official certification page on that date.

Coverage: 5 domains, 34 named official competencies, bilingual lessons, two original scenario questions per domain, one timed theory blueprint per locale, and a 120-minute human-graded performance rehearsal aligned with official weights.

Limits: this is draft study material, not independently approved or published. The theory blueprint complements but does not substitute for the performance rehearsal. The bank has two questions per domain, below the long-term 60-question-per-objective authoring target. Recheck the official curriculum and exam policies before scheduling.

## Linux terminal practice / Prática no terminal Linux

Use the practical labs from the corresponding lessons. Each attempt opens an isolated Alpine shell as an unprivileged learner. Read the supplied files under `/input` and work in `/work`. Submit to freeze the files and inspect the points by criterion. A new attempt starts with fresh storage. These original exercises cover a subset of the course. The service task prepares configuration for review without running a service manager.

Abra os laboratórios nas aulas correspondentes. Cada tentativa oferece um terminal Alpine isolado com usuário sem privilégios. Leia os arquivos em `/input` e trabalhe em `/work`. Ao enviar, o sistema congela os arquivos e mostra os pontos por critério. Cada nova tentativa começa com armazenamento limpo. Os exercícios originais cobrem parte do curso. A tarefa de serviço prepara a configuração para revisão sem iniciar o gerenciador de serviços.

| Lesson / Aula | Lab / Laboratório | Evidence / Evidência |
| --- | --- | --- |
| Essential Commands / Comandos essenciais | [Triage / Triagem](labs/lfcs-log-triage.json) | Filtered lines, distinct nodes and event count / Linhas filtradas, nós distintos e total de eventos |
| Operations and Deployment / Operações e implantação | [Configuration / Configuração](labs/lfcs-service-config.json) | Rollback copy, edited settings and endpoint / Cópia para reversão, ajustes e endereço com porta |
| Storage / Armazenamento | [Backup](labs/lfcs-private-backup.json) | Contents, Linux mode and checksum / Conteúdo, modo Linux e resumo |

### Review after submission / Revisão após o envio

**Logs.** Matching ERROR anywhere includes a warning about a previous error. Compare fields 3 and 4 exactly. One node failed twice, giving three failures across two nodes. / Buscar ERROR na linha inteira inclui um aviso sobre um erro anterior. Compare os campos 3 e 4 por igualdade. Um nó falhou duas vezes, o que dá três falhas em dois nós.

```sh
awk '$3=="api" && $4=="ERROR"' /input/events.log > failures.log
awk '{print $2}' failures.log | sort -u > nodes.txt
wc -l < failures.log > count.txt
```

**Collector / Coletor.** Review the diff before deploying. The loopback listener excludes remote clients. A broad replacement of zeroes can also corrupt the port. / Confira as diferenças antes da implantação. O endereço de loopback impede o acesso de clientes remotos. Uma troca indiscriminada de zeros também pode alterar a porta.

```sh
cp /input/collector.conf previous.conf
sed -e 's/^LISTEN=.*/LISTEN=127.0.0.1/' -e 's/^RETRIES=.*/RETRIES=3/' previous.conf > collector.conf
diff -u previous.conf collector.conf
awk -F= '$1=="LISTEN"{ip=$2} $1=="PORT"{print ip ":" $2}' collector.conf > endpoints.txt
```

**Backup.** Changing permissions leaves the digest unchanged. Check the mode separately. If the file exists, a new umask alone leaves its permissions intact. / Mudar permissões mantém o resumo. Confira o modo separadamente. Se o arquivo já existir, alterar apenas a umask mantém suas permissões.

```sh
cp /input/accounts.csv backup.csv
chmod 600 backup.csv
stat -c '%a' backup.csv
printf '%s' "$(sha256sum backup.csv | cut -d' ' -f1)" > backup.sha256
cmp /input/reference.sha256 backup.sha256
```

[BusyBox commands / Comandos BusyBox](https://busybox.net/downloads/BusyBox.html) · [Linux file modes / Modos Linux](https://man7.org/linux/man-pages/man7/inode.7.html)
