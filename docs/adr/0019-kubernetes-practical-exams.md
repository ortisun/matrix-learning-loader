# 0019 Compose Kubernetes practical exams from qualified tasks

## Context

The CKA and CKAD are timed practical exams: about seventeen tasks spread over a few clusters, each task worth a share of the score, solved in one terminal by switching kubectl contexts. Learners need mock exams with the same shape: a timer, task navigation, partial credit per task, a breakdown by domain and time to review the environment afterwards.

The platform already has the pieces for one task: `kubernetes-task/v1` laboratories ([ADR 0017](0017-kubernetes-task-laboratories.md)), learner attempts on a kind cluster per attempt ([ADR 0018](0018-kubernetes-task-attempts-on-kind.md)), and practical exam blueprints with a strict access profile and a deadline. Every layer of an attempt assumes one specification: the scenario fingerprint that authorises the terminal, the single terminal runtime, the single submission and the practical result shape.

## Decision

A mock exam is a scenario in its own format, `kubernetes-exam/v1`, so that an exam attempt is still one attempt with one specification.

- **Format.** The document lists the clusters (a kubectl context, one or two nodes, the learner's access) and the tasks. Each task embeds a complete `kubernetes-task/v1` document with its cluster, a weight and a curriculum domain. `learning_domain::kubernetes_exam` validates it:
  - weights add up to 100;
  - every task fits its cluster's nodes and access;
  - task ids are unique;
  - tasks on the same cluster name disjoint namespaces.
- **Authoring.** Authors write a `kubernetes-exam-manifest/v1` file that references task files. `compose` embeds them into the published document, so every task keeps a single source file.
- **Verification and qualification.** `kind-task-lab verify-exam MANIFEST` creates one fresh cluster per context on a shared Docker network. It runs every setup, requires each untouched task to score below 50, applies every reference solution, and requires every task to score 100. The clusters and the network are always removed. This catches tasks that interfere with each other on a shared cluster. The scenario qualification worker will run the same check for `kubernetes-exam/v1` revisions.
- **Grading.** Each check's points are multiplied by its task's weight, so an exam's maximum is 10 000. The result keeps the practical result shape, with criteria named `task-id/check-id`, and the domain breakdown is derived from the document. Readiness, statistics and the error notebook therefore read exam results like any other practical result.
- **Attempts**, in the next steps:
  - an exam attempt provisions its clusters on the attempt's network, with one learner kubeconfig that holds a context per cluster, in a single kubectl terminal;
  - practical blueprints accept exam scenarios;
  - the exam page adds task navigation, flags, drafts and time per task;
  - after grading, the clusters stay available for a review period.

## Alternatives

- **A new attempt kind with its own tables.** Rejected: it would duplicate the terminal ticket, lease and runtime authority, the strict exam lock and the evidence validators, all of which are keyed by one attempt and one specification.
- **One cluster per task.** Rejected: seventeen kind clusters per attempt would need around 10 GB of memory.
- **Referencing task revisions by id inside the exam.** Rejected for the published document: the fingerprint that authorises the terminal and the evidence must cover the exact tasks, so they are embedded. The manifest keeps the references for authors.

## Consequences

- Verifying an exam takes a few minutes and needs Docker, kind and the pinned node image, like task verification.
- Namespace separation is checked statically from what tasks name. Cluster-wide changes, such as nodes or cluster-scoped resources, are only caught by the composite verification.
- An exam lasts at most two hours, the same limit as other scenarios.
