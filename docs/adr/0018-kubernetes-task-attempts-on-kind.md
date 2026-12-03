# 0018 Run learner Kubernetes tasks on a kind cluster per attempt

## Context

[ADR 0017](0017-kubernetes-task-laboratories.md) defined `kubernetes-task/v1` laboratories and an author command that verifies them on a disposable kind cluster. Learners still cannot run them: scenario publication ([ADR 0010](0010-scenario-runtime-qualification.md)) only accepts container scenarios, attempts only know the `container` and `kind-rbac` providers, and the terminal broker only attaches to the network-less container profile.

A learner who holds a kubeconfig for a kind cluster is close to the host. Every kind node is a privileged Docker container, so anyone who may create a privileged or `hostPath` Pod can become root on the node and, from there, on the Docker host. The platform runs locally today, but the isolation rules must be explicit before learners get a terminal.

## Decision

### Publication

A `kubernetes-task/v1` document is a scenario like any other. It is imported from a content package, qualified and approved through the existing queue and review events. Only the provider work differs:

- The SQL document validator accepts the exact top-level keys of the task format, and `catalog-check` validates the document with `learning_domain::kubernetes_task` before storing it. The package TTL must equal the task's `ttl_seconds`.
- The qualification worker runs `kind-task-lab` verification (setup below 50, reference solution 100, cluster always deleted) and reports contract `kubernetes-task/v1`. PostgreSQL accepts the report only when its scenario, version and fingerprint match the stored document, its check identifiers and points equal the document's checks in order, and each score equals the points of its passed checks.
- The qualification contract is derived from the document format, never from the report. The lease for this contract is 15 minutes and the worker's run budget 14 minutes; container qualification keeps 6 minutes.
- The lesson's laboratory list hides a `kubernetes-task/v1` scenario until attempts for it exist, so approving one never produces a broken container attempt.

### Attempts

- **Provider.** An attempt of a `kubernetes-task/v1` scenario has execution provider `kubernetes-task`; PostgreSQL pairs the provider with the format.
- **One cluster per attempt.** The laboratory worker creates a kind cluster named `matrix-kt-<attempt>` with the pinned node image on a Docker network of the same name, so attempts cannot reach each other. It applies the setup once with the administrator kubeconfig and marks it done in the cluster, so a restarted worker adopts the cluster instead of repeating the setup. Provisioning runs off the async runtime so other attempts keep moving.
- **Learner access.**
  - For `access: namespace`, the learner's kubeconfig holds a ServiceAccount token bound to the `edit` ClusterRole only in the namespaces that the setup created.
  - Those namespaces enforce the `baseline` Pod Security level, which forbids privileged Pods, host namespaces, `hostPath` volumes and added capabilities. `restricted` would also reject ordinary task workloads, such as a Deployment without a security context, so it is not used.
  - `access: cluster-admin` gives full control of the cluster and therefore of its nodes. Such tasks are offered only when the operator declares learners trusted with `MATRIX_KIND_TRUSTED_LEARNERS=1`, which is the local single-user setting. Otherwise the request is refused.
- **Terminal.** The terminal runs in a separate container from a local `kubectl` image (the pinned Alpine base plus `kubectl` copied from the pinned node image, see `infrastructure/labs/kubectl/Dockerfile`), attached only to the attempt's network. The learner kubeconfig on a tmpfs points to the control plane's internal address. The container has the same limits as the container profile: non-root, read-only root filesystem, no capabilities, `no-new-privileges`, and bounded memory, CPU, processes and files. The broker verifies this second profile by its provider label before attaching.
- **Quotas and expiry.** A learner has at most two active Kubernetes attempts, and the worker caps concurrent clusters with `MATRIX_KIND_CLUSTER_LIMIT` (default 4). An attempt expires after the task's `ttl_seconds`. Expiry and completion delete the cluster and the terminal container, and the worker retries cleanup until both are gone.
- **Grading.** On submission the worker evaluates the checks with the administrator kubeconfig, never the learner's, and `learning_domain::kubernetes_task` computes the score. The result follows the existing practical grade shape: the scenario, its version, the evaluator `kubernetes-task/1`, per-check evidence and the scenario fingerprint (SHA-256 of the stored document). Readiness and the practical record read it like any other laboratory result.

## Alternatives

- **A shared long-lived cluster with a namespace per learner.** Rejected: CKA tasks change nodes and cluster-scoped objects, and leftover state from one attempt would affect the next.
- **Nested virtual machines per attempt.** These give stronger isolation but need minutes to start and a hypervisor on the host. They remain the path for hosted, multi-tenant deployments.
- **Giving the terminal the administrator kubeconfig.** Rejected: it makes namespace-scoped tasks equivalent to root on the host.

## Consequences

- Each active attempt costs one kind cluster, roughly 600 MB of memory for one node, so concurrency is bounded by configuration rather than demand.
- Tasks that need node access or cluster-admin are only available in trusted deployments until a stronger isolation provider exists.
- The attempt network has a gateway to the Docker host. Services that the host publishes on all interfaces are reachable from the terminal, so the execution host publishes only on loopback.
- Qualification of a Kubernetes task takes about a minute per task and needs Docker, kind and the pinned node image on the worker host.
