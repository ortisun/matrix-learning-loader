#!/usr/bin/env bash
# Exercises the authored examples against an isolated, disposable Kubernetes API.
set -euo pipefail
cd "$(dirname "$0")/../.."

scratch=$(mktemp -d)
cluster="cks-examples-$(uuidgen | tr '[:upper:]' '[:lower:]' | cut -c 1-12)"
study_image='alpine@sha256:f59abe656b692d901e184be3445e084786602108599d2a51d229c0f5a48c71bf'
local_study_image="docker.io/library/alpine:$cluster"
cleanup() {
    kind delete cluster --name "$cluster" --kubeconfig "$scratch/kubeconfig" >/dev/null 2>&1 || true
    docker image rm "$local_study_image" >/dev/null 2>&1 || true
    rm -rf -- "$scratch"
}
trap cleanup EXIT
kind create cluster --name "$cluster" --kubeconfig "$scratch/kubeconfig" --wait 100s \
    --image 'kindest/node:v1.37.0@sha256:a1ed56cfb0e7b93589bdf97c8cd566405a265939e3620fc4f5de89adff580ae5'
kube() {
    kubectl --kubeconfig "$scratch/kubeconfig" --context "kind-$cluster" --request-timeout=15s "$@"
}
[[ $(kube version -o json | jq -er '.serverVersion.gitVersion') == v1.37.0 ]]

extract_manifest() {
    local lesson=$1 ordinal=${2:-1} destination=$1 locale
    if ((ordinal > 1)); then destination="$lesson-block-$ordinal"; fi
    for locale in en-US pt-BR; do
        jq -r .body "content/programs/cncf/cks/lessons/$lesson.$locale.json" | awk -v ordinal="$ordinal" '
            /^```yaml$/ && !inside { inside=1; block++; next }
            /^```$/ && inside { if (block == ordinal) closed=1; inside=0; next }
            inside && block == ordinal { print }
            END { if (!closed) exit 1 }
        ' > "$scratch/$destination.$locale.yaml"
        [[ -s $scratch/$destination.$locale.yaml ]]
    done
    cmp "$scratch/$destination.en-US.yaml" "$scratch/$destination.pt-BR.yaml"
}

for namespace in cks-network-study ingress-study cks-rbac-study cks-identity-study cks-kernel-study cks-secret-study; do
    kube create namespace "$namespace"
done

for lesson in network-policies ingress-tls; do
    extract_manifest "$lesson"
    kube apply --server-side --dry-run=server --validate=strict \
        --field-manager=cks-examples -f "$scratch/$lesson.en-US.yaml"
done
echo 'NetworkPolicy and Ingress examples passed strict admission dry-run.'

extract_manifest rbac-scope-r2
kube apply --server-side --dry-run=server --validate=strict --field-manager=cks-examples \
    -f "$scratch/rbac-scope-r2.en-US.yaml" -o json |
    jq -se 'map(if .kind == "List" then .items[] else . end) |
        map([.kind,.metadata.namespace]) | sort == [
        ["Role","cks-rbac-study"],
        ["RoleBinding","cks-rbac-study"],
        ["ServiceAccount","cks-rbac-study"]
    ]' >/dev/null || { echo 'Unexpected resource set in the RBAC example.' >&2; exit 1; }
kube apply --server-side --validate=strict --field-manager=cks-examples \
    -f "$scratch/rbac-scope-r2.en-US.yaml"

expect_permission() {
    local expected=$1 account_namespace=$2 account=$3 namespace=$4 verb=$5 resource=$6
    local result exit_code=0
    result=$(kube auth can-i "$verb" "$resource" --namespace "$namespace" \
        --as="system:serviceaccount:$account_namespace:$account" \
        --as-group=system:authenticated --as-group=system:serviceaccounts \
        --as-group="system:serviceaccounts:$account_namespace") || exit_code=$?
    if [[ $expected == yes && $result == yes && $exit_code == 0 ]] ||
       [[ $expected == no && $result == no && $exit_code == 1 ]]; then
        return
    fi
    echo "Unexpected authorization outcome for $account $verb $resource in $namespace" >&2
    return 1
}
expect_permission yes cks-rbac-study inventory-reader cks-rbac-study list pods
expect_permission no cks-rbac-study inventory-reader cks-rbac-study get pods
expect_permission no cks-rbac-study inventory-reader cks-rbac-study create pods
expect_permission no cks-rbac-study inventory-reader cks-rbac-study list secrets
expect_permission no cks-rbac-study inventory-reader cks-identity-study list pods
expect_permission no cks-rbac-study default cks-rbac-study list pods
echo 'RBAC allowed only the listed action among the tested accounts, resources and namespaces.'

extract_manifest service-account-isolation
awk '/^---$/{exit} {print}' "$scratch/service-account-isolation.en-US.yaml" > "$scratch/service-account.yaml"
awk 'part {print} /^---$/{part=1}' "$scratch/service-account-isolation.en-US.yaml" > "$scratch/pod.yaml"
kube apply --server-side --dry-run=server --validate=strict -f "$scratch/service-account.yaml" -o json |
    jq -e '.kind == "ServiceAccount" and .metadata.name == "batch-no-api"
           and .metadata.namespace == "cks-identity-study" and .automountServiceAccountToken == false' >/dev/null
kube apply --server-side --validate=strict -f "$scratch/service-account.yaml"
kube apply --server-side --dry-run=server --validate=strict -f "$scratch/pod.yaml" -o json |
    jq -e '.kind == "Pod" and .metadata.namespace == "cks-identity-study"
           and .spec.serviceAccountName == "batch-no-api"
           and (.spec.automountServiceAccountToken == null)
           and ([.spec.volumes[]?.projected.sources[]? | has("serviceAccountToken")] | any | not)' >/dev/null

# Change only the Pod-level override and inspect admission without scheduling a workload.
kube create --dry-run=client --validate=strict -f "$scratch/pod.yaml" -o json |
    jq '.spec.automountServiceAccountToken = true' |
    kube apply --server-side --dry-run=server --validate=strict -f - -o json |
    jq -e '.spec.automountServiceAccountToken == true
           and ([.spec.volumes[]?.projected.sources[]? | has("serviceAccountToken")] | any)' >/dev/null
[[ -z $(kube get pods -n cks-identity-study -o name) ]]
echo 'Pod admission honored the ServiceAccount default and a Pod override without starting a workload.'

extract_manifest kernel-workload-profiles
kube label namespace cks-kernel-study \
    pod-security.kubernetes.io/enforce=restricted pod-security.kubernetes.io/enforce-version=v1.37
kube create --dry-run=server --validate=strict -f "$scratch/kernel-workload-profiles.en-US.yaml" -o json |
    jq -e --arg image "$study_image" '
        .kind == "Pod" and .metadata.name == "seccomp-study"
        and .metadata.namespace == "cks-kernel-study"
        and .spec.restartPolicy == "Never" and .spec.automountServiceAccountToken == false
        and .spec.securityContext.runAsNonRoot and .spec.securityContext.runAsUser == 10001
        and .spec.securityContext.seccompProfile.type == "RuntimeDefault"
        and (.spec.volumes // [] | length) == 0
        and (.spec.initContainers // [] | length) == 0
        and (.spec.containers | length) == 1
        and (.spec.containers[0] | .name == "observer" and .image == $image
             and .imagePullPolicy == "Never" and .securityContext.readOnlyRootFilesystem
             and .securityContext.allowPrivilegeEscalation == false
             and .securityContext.capabilities.drop == ["ALL"]
             and .command == ["/bin/sh","-c","grep -E '\''^(Seccomp|NoNewPrivs):'\'' /proc/self/status"]
             and (.args // [] | length) == 0)
    ' >/dev/null || { echo 'Unexpected configuration in the seccomp study Pod.' >&2; exit 1; }

# Export the locally available platform so kind does not need other variants of the digest.
study_platform=$(docker image inspect "$study_image" --format '{{.Os}}/{{.Architecture}}')
docker tag "$study_image" "$local_study_image"
docker image save --platform "$study_platform" --output "$scratch/study-image.tar" "$local_study_image"
kind load image-archive "$scratch/study-image.tar" --name "$cluster"

observe_study_pod() {
    local namespace=$1 name=$2 manifest=$3
    kube create --dry-run=client --validate=strict -f "$manifest" -o json |
        jq --arg image "$local_study_image" '.spec.containers[0].image = $image' |
        kube create --validate=strict -f - >/dev/null || return 1
    if ! kube wait --request-timeout=60s -n "$namespace" --timeout=50s \
        --for="jsonpath={.status.phase}=Succeeded" "pod/$name" >/dev/null; then
        kube get "pod/$name" -n "$namespace" >&2
        return 1
    fi
    kube logs -n "$namespace" "$name" -c observer
}

observe_study_pod cks-kernel-study seccomp-study "$scratch/kernel-workload-profiles.en-US.yaml" | awk '
    $1 == "Seccomp:" && $2 == "2" { filter++ }
    $1 == "NoNewPrivs:" && $2 == "1" { no_new_privileges++ }
    END { if (NR != 2 || filter != 1 || no_new_privileges != 1) exit 1 }
' || { echo 'The process did not report the expected kernel controls.' >&2; exit 1; }
echo 'The confined process reported Seccomp mode 2 and NoNewPrivs 1.'

extract_manifest pod-security-admission
kube create --dry-run=server --validate=strict -f "$scratch/pod-security-admission.en-US.yaml" -o json |
    jq -e '.kind == "Namespace" and .metadata.name == "cks-admission-study"
        and .metadata.labels["pod-security.kubernetes.io/enforce"] == "restricted"
        and .metadata.labels["pod-security.kubernetes.io/enforce-version"] == "v1.37"' >/dev/null
kube create --validate=strict -f "$scratch/pod-security-admission.en-US.yaml"
extract_manifest pod-security-admission 2
kube create --dry-run=client --validate=strict -f "$scratch/pod-security-admission-block-2.en-US.yaml" \
    -o json > "$scratch/admission-pod.json"
jq -e '.kind == "Pod" and .metadata.namespace == "cks-admission-study"
    and .spec.securityContext.seccompProfile.type == "RuntimeDefault"' "$scratch/admission-pod.json" >/dev/null
kube create --dry-run=server --validate=strict -f "$scratch/admission-pod.json" >/dev/null
jq 'del(.spec.securityContext.seccompProfile)' "$scratch/admission-pod.json" > "$scratch/missing-seccomp.json"
if kube create --dry-run=server --validate=strict -f "$scratch/missing-seccomp.json" \
    >"$scratch/admission-rejection" 2>&1; then
    echo 'Restricted admission accepted a Pod without the explicit seccomp profile.' >&2
    exit 1
fi
grep -F 'violates PodSecurity "restricted:v1.37"' "$scratch/admission-rejection" | grep -F 'seccompProfile' >/dev/null
[[ -z $(kube get pods -n cks-admission-study -o name) ]]
echo 'Restricted admission accepted the compliant dry-run and rejected the Pod missing explicit seccomp.'

extract_manifest secret-access-controls
kube label namespace cks-secret-study \
    pod-security.kubernetes.io/enforce=restricted pod-security.kubernetes.io/enforce-version=v1.37
awk '/^---$/{exit} {print}' "$scratch/secret-access-controls.en-US.yaml" > "$scratch/study-secret.yaml"
awk 'part {print} /^---$/{part=1}' "$scratch/secret-access-controls.en-US.yaml" > "$scratch/secret-study-pod.yaml"
kube create --dry-run=server --validate=strict -f "$scratch/study-secret.yaml" -o json |
    jq -e '.kind == "Secret" and .metadata.name == "synthetic-settings"
        and .metadata.namespace == "cks-secret-study" and .type == "Opaque"
        and (.data | keys == ["fixture"] and (.fixture | @base64d) == "study-value")' >/dev/null
kube create --validate=strict -f "$scratch/study-secret.yaml" >/dev/null
secret_probe="test -s /etc/study/fixture && printf 'fixture-file-ready\\n'"
kube create --dry-run=server --validate=strict -f "$scratch/secret-study-pod.yaml" -o json |
    jq -e --arg image "$study_image" --arg probe "$secret_probe" '
        .kind == "Pod" and .metadata.name == "secret-study"
        and .metadata.namespace == "cks-secret-study"
        and .spec.restartPolicy == "Never" and .spec.securityContext.runAsNonRoot
        and .spec.securityContext.runAsUser == 10001
        and .spec.securityContext.seccompProfile.type == "RuntimeDefault"
        and .spec.serviceAccountName == "default" and .spec.automountServiceAccountToken == false
        and (.spec.initContainers // [] | length) == 0
        and (.spec.volumes | length == 1 and .[0].name == "settings"
             and .[0].secret.secretName == "synthetic-settings"
             and .[0].secret.items == [{"key":"fixture","path":"fixture"}])
        and (.spec.containers | length == 1 and (.[0] |
             .name == "observer" and .image == $image and .imagePullPolicy == "Never"
             and .securityContext.readOnlyRootFilesystem and .securityContext.allowPrivilegeEscalation == false
             and .securityContext.capabilities.drop == ["ALL"]
             and .command == ["/bin/sh","-c",$probe] and (.args // [] | length) == 0
             and .volumeMounts == [{"name":"settings","mountPath":"/etc/study","readOnly":true}]))
    ' >/dev/null || { echo 'Unexpected configuration in the Secret study Pod.' >&2; exit 1; }
expect_permission no cks-secret-study default cks-secret-study get secrets/synthetic-settings
secret_observation=$(observe_study_pod cks-secret-study secret-study "$scratch/secret-study-pod.yaml")
[[ $secret_observation == fixture-file-ready ]]
echo 'The Secret file reached the Pod while the workload identity lacked API permission to read the Secret.'
