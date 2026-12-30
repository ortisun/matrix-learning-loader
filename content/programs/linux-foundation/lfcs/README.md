# LFCS study package

Official curriculum and exam pages read on **2026-12-30** (the coverage file keeps the curriculum version of 2026-12-06, which has not changed).

Coverage: 5 domains and 34 named official competencies, in 42 lessons in Portuguese and English. `lesson-order.json` holds the reading order. Each lesson has four questions of its own (`lesson-questions.json`). The last lesson is a two-hour rehearsal of 17 tasks with its own marking script.

How the lessons were tested: every command shown with an output ran on two local virtual machines, `lab` (Ubuntu 26.04) and `alma` (AlmaLinux 10), restarts included, and the outputs in the text are the ones obtained. The first lesson teaches how to create the same machines with Lima. A block marked `sh` was not executed.

Limits: this is study material, not independently approved. The six lessons of the first edition are kept as retired (`retired-lessons.json`) and send the reader to the lesson that replaced them. The theory blueprint complements the rehearsal and does not replace it. Check the official pages again before scheduling the exam.

## Linux terminal practice / Prática no terminal Linux

The three laboratories practise one lesson, [files, text and permissions](lessons/), and open from it (`lesson-labs.json`). Each attempt opens an isolated Alpine shell as an unprivileged learner. Read the supplied files under `/input` and work in `/work`. Submit to freeze the files and inspect the points by criterion. A new attempt starts with fresh storage. The other lessons use the virtual machines, because they need systemd, disks, a kernel or a second computer.

Os três laboratórios praticam uma aula, a de arquivos, texto e permissões, e abrem a partir dela. Cada tentativa oferece um terminal Alpine isolado, com um usuário sem privilégios. Leia os arquivos em `/input` e trabalhe em `/work`. Ao enviar, o sistema congela os arquivos e mostra os pontos por critério. Cada nova tentativa começa com armazenamento limpo. As outras aulas usam as máquinas virtuais, porque precisam do systemd, de discos, de um kernel ou de um segundo computador.

| Lab / Laboratório | Evidence / Evidência |
| --- | --- |
| [Triage / Triagem](labs/lfcs-log-triage.json) | Filtered lines, distinct nodes and event count / Linhas filtradas, nós distintos e total de eventos |
| [Configuration / Configuração](labs/lfcs-service-config.json) | Rollback copy, edited settings and endpoint / Cópia para reversão, ajustes e endereço com porta |
| [Backup](labs/lfcs-private-backup.json) | Contents, Linux mode and checksum / Conteúdo, modo Linux e resumo |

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
