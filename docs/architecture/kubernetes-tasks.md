# Kubernetes task laboratories

`kubernetes-task/v1` files ([ADR 0017](../adr/0017-kubernetes-task-laboratories.md)) describe a laboratory on a disposable kind cluster: setup steps, weighted checks and a reference solution. The format, its limits and the score live in `learning_domain::kubernetes_task`; the [authoring guide](../content-authoring/import.md) and `providers/kubernetes/examples/scale-web.task.json` show a complete file.

## Probes

| `type` | Observation |
|---|---|
| `jsonpath` | `kubectl get RESOURCE -o jsonpath=PATH` equals, contains or matches (RE2) a value |
| `exists`, `absent` | `kubectl get RESOURCE` succeeds or fails |
| `ready` | `kubectl rollout status` (Deployment, StatefulSet, DaemonSet) or `kubectl wait --for=condition=Ready` (Pod) within 90 s |
| `can_i` | `kubectl auth can-i VERB RESOURCE --as=SUBJECT` returns the expected answer |
| `exec` | a temporary Pod with a pinned `registry.k8s.io` or `docker.io/library` image runs a command with the expected exit status and optional output |
| `node_file` | a file exists (optionally containing a string) or is absent on the control-plane or worker node |

Steps apply a YAML stream, run `kubectl` arguments or run a root shell script on a node. Cluster-target flags such as `--kubeconfig`, `--context` and `--server` are rejected.

## Verify a task

```sh
cargo build --locked -p kind-rbac-lab --bin kind-task-lab
target/debug/kind-task-lab verify providers/kubernetes/examples/scale-web.task.json
```

The command needs Docker, kind v0.33.0 and the pinned `kindest/node:v1.37.0` image. It creates a fresh cluster (with one worker when `cluster.nodes` is 2), applies the setup, observes every check, applies the solution and observes again, then deletes the cluster. It fails unless the untouched setup scores below 50 and the solution scores 100, and prints both evaluations as JSON. The example takes under a minute on a laptop.

Every `kubernetes-task/v1` file under `content/programs/*/*/labs/` is validated by the unit tests of `learning_domain`.
