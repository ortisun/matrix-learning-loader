#!/usr/bin/env bash
# Exercises the bounded Kind RBAC evaluator against one disposable cluster.
set -euo pipefail
umask 077
cd "$(dirname "$0")/../.."

kind_bin=kind
docker_bin=docker
jq_bin=${JQ_BIN:-jq}
timeout_bin=${TIMEOUT_BIN:-timeout}
operator=${KIND_RBAC_LAB_BIN:-target/debug/kind-rbac-lab}
scenario=${KIND_RBAC_SCENARIO:-content/programs/cncf/cks/labs/namespace-configmap-reader.json}
kind_version=v0.33.0
server_version=v1.37.0
node_image='kindest/node:v1.37.0@sha256:a1ed56cfb0e7b93589bdf97c8cd566405a265939e3620fc4f5de89adff580ae5'
scratch=$(mktemp -d)
returned_cluster=
managed_cluster=
provider_pid=
export KIND_EXPERIMENTAL_PROVIDER=docker

kind_call() { "$timeout_bin" -k 2s 15s "$kind_bin" "$@"; }
docker_call() { "$timeout_bin" -k 2s 10s "$docker_bin" "$@"; }

cluster_inventory() {
    kind_call get clusters 2>/dev/null | LC_ALL=C sort
}

node_inventory() {
    docker_call ps -a --filter label=io.x-k8s.kind.cluster \
        --format '{{.ID}} {{.Label "io.x-k8s.kind.cluster"}}' | LC_ALL=C sort
}

cleanup() {
    local status=$?
    set +e
    if [[ -n $provider_pid ]] && kill -0 "$provider_pid" 2>/dev/null; then
        # Let the provider's normal synchronous teardown finish. Terminating it
        # here could bypass the cleanup path this harness is meant to prove.
        wait "$provider_pid"
    fi
    # The provider normally removes the cluster before emitting its report. This
    # is an exact-name fallback for a later assertion failure, never a sweep.
    if [[ -n $managed_cluster ]] && cluster_inventory | grep -Fxq -- "$managed_cluster"; then
        "$timeout_bin" -k 2s 45s "$kind_bin" delete cluster --name "$managed_cluster" \
            --kubeconfig "$scratch/fallback-kubeconfig" >/dev/null 2>&1 || true
    fi
    rm -rf -- "$scratch"
    return "$status"
}
trap cleanup EXIT

for command in "$kind_bin" "$docker_bin" "$jq_bin" "$timeout_bin" openssl; do
    command -v "$command" >/dev/null
done
[[ -x $operator ]]
[[ -r $scenario ]]
actual_kind_version=$(kind_call version | awk 'NR == 1 { print $2 }')
if [[ $actual_kind_version != "$kind_version" ]]; then
    echo "Kind $kind_version is required; found ${actual_kind_version:-unknown}." >&2
    exit 1
fi
docker_call info >/dev/null
"$jq_bin" -e . "$scenario" >/dev/null

write_policy() {
    local name=$1 document=$2
    printf '%s\n' "$document" > "$scratch/$name.json"
}

document_sha256() {
    openssl dgst -sha256 -r "$1" | awk '{print $1}'
}

# Invalid input must fail before a namespace, Role, ServiceAccount, or Kind
# cluster exists. Inventory comparisons protect unrelated local clusters too.
write_policy invalid-wildcard \
    '{"rules":[{"resources":["*"],"verbs":["get"]}]}'
write_policy invalid-metadata \
    '{"metadata":{"namespace":"kube-system"},"rules":[{"resources":["configmaps"],"verbs":["get"]}]}'
printf '%s\n' 'matrix-kind-rbac-private-sentinel' > "$scratch/operator-kubeconfig"
cp "$scratch/operator-kubeconfig" "$scratch/expected-kubeconfig"

initial_clusters=$(cluster_inventory)
initial_nodes=$(node_inventory)
assert_inventory_unchanged() {
    [[ $(cluster_inventory) == "$initial_clusters" ]]
    [[ $(node_inventory) == "$initial_nodes" ]]
}

assert_invalid_before_provisioning() {
    local name=$1
    if KUBECONFIG="$scratch/operator-kubeconfig" KIND_EXPERIMENTAL_PROVIDER=docker \
        "$operator" "$scenario" "$scratch/$name.json" \
        >"$scratch/$name.stdout" 2>"$scratch/$name.stderr"; then
        echo "The provider accepted invalid policy $name." >&2
        exit 1
    fi
    [[ ! -s $scratch/$name.stdout ]]
    [[ -s $scratch/$name.stderr ]]
    cmp "$scratch/expected-kubeconfig" "$scratch/operator-kubeconfig"
    assert_inventory_unchanged
}
assert_invalid_before_provisioning invalid-wildcard
assert_invalid_before_provisioning invalid-metadata

write_policy empty '{"rules":[]}'
write_policy configmap-get \
    '{"rules":[{"resources":["configmaps"],"verbs":["get"]}]}'
write_policy configmap-grouped \
    '{"rules":[{"resources":["configmaps"],"verbs":["list","get"]}]}'
write_policy configmap-split \
    '{"rules":[{"resources":["configmaps"],"verbs":["get"]},{"resources":["configmaps"],"verbs":["list"]}]}'
write_policy configmap-watch \
    '{"rules":[{"resources":["configmaps"],"verbs":["get","list","watch"]}]}'
write_policy configmap-and-secret \
    '{"rules":[{"resources":["configmaps","secrets"],"verbs":["get","list"]}]}'

policies=(
    "$scratch/empty.json"
    "$scratch/configmap-get.json"
    "$scratch/configmap-grouped.json"
    "$scratch/configmap-split.json"
    "$scratch/configmap-watch.json"
    "$scratch/configmap-and-secret.json"
    "$scratch/empty.json"
)
policy_digests=()
for policy in "${policies[@]}"; do
    policy_digests+=("$(document_sha256 "$policy")")
done

# Run once so every assessment observes a replacement of the same Role in the
# same fresh cluster. Inspect the cluster while the provider owns it; the final
# JSON is deliberately emitted only after synchronous cleanup.
KUBECONFIG="$scratch/operator-kubeconfig" KIND_EXPERIMENTAL_PROVIDER=docker \
    "$operator" "$scenario" "${policies[@]}" \
    >"$scratch/report.json" 2>"$scratch/provider.stderr" &
provider_pid=$!
observed_cluster=
for _ in $(seq 1 3600); do
    observed_cluster=$(sed -nE \
        's/^Assessing on supervised cluster (matrix-lab-[0-9a-f]{32})$/\1/p' \
        "$scratch/provider.stderr" | LC_ALL=C sort -u)
    if [[ $(printf '%s\n' "$observed_cluster" | sed '/^$/d' | wc -l | tr -d ' ') == 1 ]]; then
        break
    fi
    observed_cluster=
    if ! kill -0 "$provider_pid" 2>/dev/null; then
        break
    fi
    sleep 0.05
done

if [[ -z $observed_cluster ]]; then
    if wait "$provider_pid"; then
        echo 'The provider completed before its disposable Kind cluster could be inspected.' >&2
    else
        cat "$scratch/provider.stderr" >&2
    fi
    exit 1
fi
if [[ ! $observed_cluster =~ ^matrix-lab-[0-9a-f]{32}$ ]]; then
    echo "Unexpected Kind cluster name: $observed_cluster" >&2
    exit 1
fi
if printf '%s\n' "$initial_clusters" | grep -Fxq -- "$observed_cluster"; then
    echo "The provider announced a preexisting Kind cluster: $observed_cluster" >&2
    exit 1
fi
if ! cluster_inventory | grep -Fxq -- "$observed_cluster"; then
    echo "The announced Kind cluster is not live: $observed_cluster" >&2
    exit 1
fi
managed_cluster=$observed_cluster

node_name="$observed_cluster-control-plane"
for _ in $(seq 1 200); do
    if docker_call inspect "$node_name" >"$scratch/node-inspect.json" 2>/dev/null; then
        break
    fi
    if ! kill -0 "$provider_pid" 2>/dev/null; then
        break
    fi
    sleep 0.05
done
[[ -s $scratch/node-inspect.json ]]
# The dollar names below are jq variables.
# shellcheck disable=SC2016
"$jq_bin" -e --arg cluster "$observed_cluster" --arg image "$node_image" '
    length == 1
    and .[0].Config.Image == $image
    and .[0].Config.Labels["io.x-k8s.kind.cluster"] == $cluster
    and (.[0].HostConfig.PortBindings | keys == ["6443/tcp"])
    and (.[0].HostConfig.PortBindings["6443/tcp"] | length == 1)
    and .[0].HostConfig.PortBindings["6443/tcp"][0].HostIp == "127.0.0.1"
    and (.[0].HostConfig.PortBindings["6443/tcp"][0].HostPort
        | test("^[1-9][0-9]{0,4}$"))
' "$scratch/node-inspect.json" >/dev/null

if ! wait "$provider_pid"; then
    cat "$scratch/provider.stderr" >&2
    exit 1
fi
provider_pid=
cmp "$scratch/expected-kubeconfig" "$scratch/operator-kubeconfig"
"$jq_bin" -e . "$scratch/report.json" >/dev/null
returned_cluster=$("$jq_bin" -er '.cluster' "$scratch/report.json")
[[ $returned_cluster == "$observed_cluster" ]]
assert_inventory_unchanged
if docker_call inspect "$node_name" >/dev/null 2>&1; then
    echo "The returned Kind node still exists: $node_name" >&2
    exit 1
fi

scenario_id=$("$jq_bin" -er '.id' "$scenario")
scenario_version=$("$jq_bin" -er '.version' "$scenario")
scenario_objective=$("$jq_bin" -er '.objective' "$scenario")
scenario_digest=$(document_sha256 "$scenario")
# The dollar names below are jq variables.
# shellcheck disable=SC2016
"$jq_bin" -e \
    --arg cluster "$returned_cluster" \
    --arg scenario "$scenario_id" \
    --argjson version "$scenario_version" \
    --arg objective "$scenario_objective" \
    --arg scenario_digest "$scenario_digest" \
    --arg server_version "$server_version" '
    .cluster == $cluster
    and .scenario == $scenario
    and .version == $version
    and .objective == $objective
    and .scenario_sha256 == $scenario_digest
    and .server_version == $server_version
    and .evaluator == "kubernetes-sar/1"
    and (.assessments | length == 7)
    and ([.assessments[].role_uid] | unique | length == 1)
    and (.assessments[0].role_uid | type == "string" and length > 0)
    and ([.assessments[].role_revision] | unique | length == 7)
    and all(.assessments[].role_revision; type == "string" and length > 0)
' "$scratch/report.json" >/dev/null

assert_assessment() {
    local index=$1 score=$2 earned=$3 allowed=$4 digest=$5
    # The dollar names below are jq variables.
    # shellcheck disable=SC2016
    "$jq_bin" -e \
        --argjson index "$index" \
        --argjson score "$score" \
        --argjson earned "$earned" \
        --argjson allowed "$allowed" \
        --arg digest "$digest" '
        ["configmaps", "secrets", "pods"] as $resources
        | ["get", "list", "watch", "create"] as $verbs
        | .assessments[$index] as $assessment
        | $assessment.grade as $grade
        | $assessment.evidence as $evidence
        | $assessment.policy_sha256 == $digest
        and $grade.score == $score
        and $grade.maximum == 100
        and [$grade.criteria[].path] == [
            "get-configmaps", "list-configmaps", "scoped-least-privilege"
        ]
        and [$grade.criteria[].possible] == [50, 30, 20]
        and [$grade.criteria[].earned] == $earned
        and ([$grade.criteria[].possible] | add == $grade.maximum)
        and ([$grade.criteria[].earned] | add == $grade.score)
        and ($evidence | length == 24)
        and ([$evidence[] | "\(.scope)/\(.resource)/\(.verb)"]
            | length == (unique | length))
        and ([$evidence[].scope] | unique == ["neighbor", "work"])
        and all($evidence[];
            . as $item
            | ($item.scope == "work" or $item.scope == "neighbor")
            and (($resources | index($item.resource)) != null)
            and (($verbs | index($item.verb)) != null)
            and ($item.allowed == (($allowed
                | index("\($item.scope)/\($item.resource)/\($item.verb)")) != null)))
    ' "$scratch/report.json" >/dev/null
}

assert_assessment 0 0 '[0,0,0]' '[]' "${policy_digests[0]}"
assert_assessment 1 50 '[50,0,0]' '["work/configmaps/get"]' "${policy_digests[1]}"
assert_assessment 2 100 '[50,30,20]' \
    '["work/configmaps/get","work/configmaps/list"]' "${policy_digests[2]}"
assert_assessment 3 100 '[50,30,20]' \
    '["work/configmaps/get","work/configmaps/list"]' "${policy_digests[3]}"
assert_assessment 4 80 '[50,30,0]' \
    '["work/configmaps/get","work/configmaps/list","work/configmaps/watch"]' \
    "${policy_digests[4]}"
assert_assessment 5 80 '[50,30,0]' \
    '["work/configmaps/get","work/configmaps/list","work/secrets/get","work/secrets/list"]' \
    "${policy_digests[5]}"
assert_assessment 6 0 '[0,0,0]' '[]' "${policy_digests[6]}"

echo "Kind RBAC acceptance passed for $returned_cluster; the loopback cluster and its node were removed."
