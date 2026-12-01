# 0011 Verify Kubernetes authorization in a supervised Kind laboratory

## Context

The Docker laboratory seals files from a learner workspace. Kubernetes RBAC exercises need evidence from the Kubernetes authorizer. A manifest comparison cannot establish that a permission is effective. Both types of evidence must produce the same versioned practical grade shape. [Practical evidence](0002-practical-learning-evidence.md)

## Decision

Use a disposable, version-pinned Kind cluster for a supervised provider validation. The operator supplies one scenario definition and one or more bounded policies. The provider creates a fresh namespace, a neighboring namespace and a service account. It owns the subject, namespace, Role and RoleBinding. The policy grammar accepts only explicit namespaced resources and verbs from a finite vocabulary. It accepts grouped and split rules. The operator process keeps the administrative kubeconfig in its private temporary directory. [Kind configuration](https://kind.sigs.k8s.io/docs/user/configuration/) · [Kind release](https://github.com/kubernetes-sigs/kind/releases/tag/v0.33.0)

The adapter asks the Kubernetes `SubjectAccessReview` API about the assigned identity with its service-account groups. It verifies the echoed attributes, refuses incomplete or unevaluable responses and records the full observation matrix specified by the scenario. Rust applies the scenario's weighted rubric to the observations and emits the existing practical grade shape. The first exercise exhausts the 24 combinations of its input vocabulary and two namespaces. [Kubernetes authorization review](https://kubernetes.io/docs/reference/kubernetes-api/definitions/subject-access-review-v1-authorization/) · [Service account authentication](https://kubernetes.io/docs/reference/access-authn-authz/authentication/)

Every Role replacement includes a new named readiness marker in a reserved API group. The provider checks that this group is absent from discovery. The authorizer must deny the marker before replacement and allow it before the provider collects the exercise matrix. This binds the observation to a Role revision even when the authorization cache trails a direct API read.

## Alternatives

Static manifest inspection is useful as input validation. Evaluating effective authorization requires the API server, including its RoleBinding scope and additive rules. Running all exercises against a shared cluster would reduce provisioning time and would require a separate placement and isolation decision. Per-attempt virtual machines remain relevant for workloads with privileged access or untrusted command execution.

## Consequences

The proof has an operator CLI and a reproducible acceptance harness. It exercises supervised control-plane authorization and the exact rubric. The supervised worker records owned PostgreSQL attempts and sealed authorization evidence. A separate worker grades from that evidence after teardown. An opt-in browser pilot admits explicitly enrolled learners under the same supervised worker contract. The Kind node and Docker daemon remain a trusted execution boundary on a dedicated test host. Provider placement, network containment, process-loss recovery and independent editorial review remain prerequisites for general learner access. [Operator drill](../../infrastructure/labs/README.md#supervised-kubernetes-authorization-drill) · [Browser pilot admission](../architecture/lab-submissions.md#browser-pilot-admission)
