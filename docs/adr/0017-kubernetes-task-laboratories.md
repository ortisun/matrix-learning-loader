# 0017 Describe Kubernetes laboratories as verifiable tasks on kind

## Context

The CKA, CKAD and CKS packages need many hands-on laboratories: create or fix resources, then have the result graded. The existing Kind provider validates one kind of exercise, Kubernetes RBAC, through `SubjectAccessReview` ([ADR 0011](0011-kubernetes-authorization-laboratory.md)); the Docker provider seals files from a workspace. Writing one Rust exercise per task does not scale to a certification curriculum, and authors need to know that a task is solvable and not already solved before it reaches a learner.

## Decision

A Kubernetes laboratory is a data file in the `kubernetes-task/v1` format: a pinned, disposable kind cluster (one or two nodes), setup steps (`kubectl apply` of a YAML stream, `kubectl` arguments, or a root shell script on a node), weighted checks and a reference solution. Checks observe the cluster through a closed set of probes: JSONPath values, existence or absence, readiness, `kubectl auth can-i` with impersonation, a command in a temporary Pod with a pinned image from `registry.k8s.io` or `docker.io/library`, and a file on a node. Points total 100.

`learning_domain::kubernetes_task` owns the format, its validation and the score. The Kind provider runs steps and observes probes; it never decides points. `kind-task-lab verify TASK_JSON` creates a fresh cluster, applies the setup, requires a score below 50, applies the reference solution, requires 100 and always deletes the cluster. Unit tests validate every task file in the content packages.

Running a task for a learner (provisioning a cluster per attempt, a terminal with a restricted kubeconfig, grading on submission and evidence in the practical record) is the next step and will reuse the same probes and score.

## Alternatives

- One Rust exercise per task, as for RBAC. Rejected: every new task would need code review and a release.
- Free-form shell scripts as checks. Rejected: they are hard to review, can do anything on the host and give no structured evidence.
- A shared long-lived cluster. Rejected for authoring verification: leftover state would hide broken setups.

## Consequences

Verification needs Docker, kind v0.33.0 and the pinned node image locally; it takes a few minutes per task and is run by authors and in release preparation, not in the pull request harness. Probes are a closed vocabulary: a task that needs a new kind of observation needs a format change.
