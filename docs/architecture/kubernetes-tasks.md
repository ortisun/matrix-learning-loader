# Kubernetes task laboratories

`kubernetes-task/v1` files ([ADR 0017](../adr/0017-kubernetes-task-laboratories.md)) describe a laboratory on a disposable kind cluster: setup steps, weighted checks and a reference solution. The format, its limits and the score live in `learning_domain::kubernetes_task`; the [authoring guide](../content-authoring/import.md) and `providers/kubernetes/examples/scale-web.task.json` show a complete file.

## Probes

| `type` | Observation |
|---|---|
| `jsonpath` | `kubectl get RESOURCE -o jsonpath=PATH` equals, contains or matches (RE2) a value |
| `exists`, `absent` | `kubectl get --ignore-not-found` succeeds and returns the resource name or no name |
| `ready` | `kubectl rollout status` (Deployment, StatefulSet, DaemonSet) or `kubectl wait --for=condition=Ready` (Pod) within 90 s |
| `can_i` | `kubectl auth can-i VERB RESOURCE --as=SUBJECT` returns the expected answer |
| `exec` | a temporary Pod with a pinned `registry.k8s.io` or `docker.io/library` image runs a command with the expected exit status and optional output |
| `service_stopped` | the named systemd service on the selected node reports an inactive state |
| `node_file` | a file exists (optionally containing a string) or is absent on the control-plane or worker node |

Steps apply a YAML stream, run `kubectl` arguments or run a root shell script on a node. Cluster-target flags such as `--kubeconfig`, `--context` and `--server` are rejected.

Permission checks require an explicit decision. Command checks read the terminated container's exit code before deleting the probe Pod. Missing observations defer grading through the worker retry path. The second revision of the CKS service exercise checks the live service separately from the boot configuration. Requalify and review that revision and CKS mock A revision 2 before making either available.

## Verify a task

```sh
cargo build --locked -p kind-rbac-lab --bin kind-task-lab
target/debug/kind-task-lab verify providers/kubernetes/examples/scale-web.task.json
```

The command needs Docker, kind v0.33.0 and the pinned `kindest/node:v1.37.0` image. It creates a fresh cluster (with one worker when `cluster.nodes` is 2), applies the setup, observes every check, applies the solution and observes again, then deletes the cluster. It fails unless the untouched setup scores below 50 and the solution scores 100, and prints both evaluations as JSON. The example takes under a minute on a laptop.

Every `kubernetes-task/v1` file under `content/programs/*/*/labs/` is validated by the unit tests of `learning_domain`.

## Publish a task

A task is published as a scenario ([ADR 0018](../adr/0018-kubernetes-task-attempts-on-kind.md)). The CKA, CKAD and CKS tasks are listed in each program's `kind-labs-package.json`; a `catalog-check` test fails when a task in `labs/` is missing from it. List it in a scenario package manifest with `ttl_seconds` equal to the task's own value and import it with `catalog-check --scenario-package`. The qualification worker verifies it on a disposable cluster and records contract `kubernetes-task/v1`. An independent reviewer then approves the revision, which also allows terminals for its exact document.

## Learner attempts

Starting an approved task creates an attempt with provider `kubernetes-task`. The lab worker's `--kubernetes-tasks-loop` handles each state:

| State | Work |
|---|---|
| `queued`, `provisioning` | Create kind cluster `matrix-kt-<attempt>` on a Docker network of the same name, run the setup once, issue the learner's ServiceAccount token, start terminal `matrix-kterm-<attempt>` and register it |
| `ready` | The learner works in the browser terminal with `kubectl` |
| `capturing` | Remove the terminal, then observe the checks with the administrator kubeconfig and store the evidence |
| `assessing` | Score the evidence with `learning_domain::kubernetes_task` into the practical result |
| `completed`, `failed`, `expired` | Delete the terminal, the cluster and its network, retrying until they are gone |

The learner can edit only the namespaces that the setup created, which enforce the `baseline` Pod Security level. Tasks with `access: cluster-admin` run only with `MATRIX_KIND_TRUSTED_LEARNERS=1`.

Reproduce an attempt by hand with `kind-task-lab provision TASK_JSON ATTEMPT_UUID` (prints the learner kubeconfig), `kind-task-lab grade TASK_JSON ATTEMPT_UUID` and `kind-task-lab remove ATTEMPT_UUID`. `infrastructure/labs/verify-kubernetes-task.sh` runs the whole path against PostgreSQL and kind.

## Mock exams

A mock exam composes tasks on a few clusters ([ADR 0019](../adr/0019-kubernetes-practical-exams.md)). Authors write a `kubernetes-exam-manifest/v1` file under `content/programs/<vendor>/<program>/exams/` that lists the clusters (`context`, `nodes`, `access`) and, for each task, its file, cluster, weight and domain. Weights add up to 100, and tasks on the same cluster must use different namespaces.

```sh
target/debug/kind-task-lab verify-exam content/programs/cncf/cka/exams/cka-mock-a.json
```

The command composes the exam, creates one cluster per context on a shared network, runs every setup, requires each untouched task to score below 50, applies every reference solution, requires 100 for each task, and removes the clusters and the network. `cka-mock-a` (two tasks, two clusters) passes in about three minutes.

### Publish and take an exam

List the exam manifest in a scenario package like any scenario, with `ttl_seconds` equal to the exam's. `catalog-check --scenario-package` composes it with the task files it names, which must be inside the package, and stores the `kubernetes-exam/v1` document. The qualification worker runs the same composite verification as `verify-exam`. Its lease is 30 minutes and its run budget 29 minutes. An independent reviewer approves the revision, which also allows its terminal.

Exams are not lesson laboratories. A catalog manager offers an approved exam through a practical exam blueprint (`/{locale}/admin/programs/{program}/practical-exams`). Starting the blueprint creates an attempt with provider `kubernetes-exam`, and `lab-worker --kubernetes-tasks-loop` then:

- creates `matrix-kx-<attempt>-<context>` clusters on the attempt network `matrix-kt-<attempt>`, and runs each task's setup on its cluster once;
- starts one kubectl terminal whose kubeconfig has a context per cluster;
- on submission, removes the terminal, observes every task on its cluster and stores the checks as `task/check` evidence;
- grades with the task weights, so the maximum is 10 000;
- deletes the clusters and the network.

Each cluster counts against `MATRIX_KIND_CLUSTER_LIMIT`. `infrastructure/labs/verify-kubernetes-exam.sh` runs the whole path against PostgreSQL and kind.

### The exam page

The practical exam page of a mock exam lists its tasks (`examination.read_practical_exam_tasks`): statement, cluster, weight and domain. Before grading it never shows the checks; it never shows the setup or the reference solution.

- **Open task.** Opening a task (`?task=N`) moves the attempt's focus to it (`view_practical_exam_task`). Switching tasks adds the elapsed time to the task left behind; the open task's time runs until submission.
- **Flags and notes.** Each task has a flag and up to 16 KiB of notes (`save_practical_exam_task`), saved with the revision the form was rendered with, so a stale form is refused.
- **Result.** After grading, the page shows the checks of each task and passed or not, its points and time, and whether it ended complete, partial or with no points. It also shows the points per domain, from `learning_domain::kubernetes_exam`.

Deployment: apply migration 0107 and grant the web login `EXECUTE` on the three functions.
