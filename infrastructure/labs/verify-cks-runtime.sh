#!/usr/bin/env bash
# Verifies the synthetic audit and read-only root examples in disposable kind.
set -euo pipefail
umask 077
cd "$(dirname "$0")/../.."

scratch=$(mktemp -d)
cluster="cks-runtime-$(uuidgen | tr '[:upper:]' '[:lower:]' | cut -c 1-12)"
study_image='alpine@sha256:f59abe656b692d901e184be3445e084786602108599d2a51d229c0f5a48c71bf'
local_image="docker.io/library/alpine:$cluster"
cleanup() {
    kind delete cluster --name "$cluster" --kubeconfig "$scratch/kubeconfig" >/dev/null 2>&1 || true
    docker image rm "$local_image" >/dev/null 2>&1 || true
    rm -rf -- "$scratch"
}
trap cleanup EXIT

extract_manifest() {
    local lesson=$1 locale
    for locale in en-US pt-BR; do
        jq -r .body "content/programs/cncf/cks/lessons/$lesson.$locale.json" | awk '
            $0 == "```yaml" && !opened { opened=1; next }
            $0 == "```" && opened && !closed { closed=1; next }
            opened && !closed { print }
            END { if (!closed) exit 1 }
        ' > "$scratch/$lesson.$locale.yaml"
    done
    cmp "$scratch/$lesson.en-US.yaml" "$scratch/$lesson.pt-BR.yaml"
}

extract_manifest kubernetes-audit-evidence
cmp "$scratch/kubernetes-audit-evidence.en-US.yaml" - <<'POLICY'
apiVersion: audit.k8s.io/v1
kind: Policy
omitStages:
  - RequestReceived
rules:
  - level: Metadata
    verbs: ["get"]
    resources:
      - group: ""
        resources: ["configmaps"]
    namespaces: ["matrix-audit"]
  - level: None
POLICY
audit_policy=$(printf '%s' "$scratch/kubernetes-audit-evidence.en-US.yaml" | jq -Rs .)
cat > "$scratch/kind.yaml" <<CONFIG
apiVersion: kind.x-k8s.io/v1alpha4
kind: Cluster
nodes:
  - role: control-plane
    extraMounts:
      - hostPath: $audit_policy
        containerPath: /etc/kubernetes/matrix-audit.yaml
        readOnly: true
    kubeadmConfigPatches:
      - |
        apiVersion: kubeadm.k8s.io/v1beta4
        kind: ClusterConfiguration
        apiServer:
          extraArgs:
            - name: audit-policy-file
              value: /etc/kubernetes/matrix-audit.yaml
            - name: audit-log-path
              value: /var/log/matrix-audit/events.jsonl
            - name: audit-log-mode
              value: blocking
          extraVolumes:
            - name: matrix-audit-policy
              hostPath: /etc/kubernetes/matrix-audit.yaml
              mountPath: /etc/kubernetes/matrix-audit.yaml
              readOnly: true
              pathType: File
            - name: matrix-audit-log
              hostPath: /var/log/matrix-audit
              mountPath: /var/log/matrix-audit
              pathType: DirectoryOrCreate
CONFIG
kind create cluster --name "$cluster" --kubeconfig "$scratch/kubeconfig" --config "$scratch/kind.yaml" --wait 100s \
    --image 'kindest/node:v1.37.0@sha256:a1ed56cfb0e7b93589bdf97c8cd566405a265939e3620fc4f5de89adff580ae5'
kube() {
    kubectl --kubeconfig "$scratch/kubeconfig" --context "kind-$cluster" --request-timeout=15s "$@"
}
[[ $(kube version -o json | jq -er '.serverVersion.gitVersion') == v1.37.0 ]]

kube create namespace matrix-audit
kube create namespace matrix-immutable
for namespace in matrix-audit matrix-immutable; do
    kube create configmap study-canary -n "$namespace" --from-literal=marker=synthetic-config
    kube get --raw "/api/v1/namespaces/$namespace/configmaps/study-canary" |
        jq -e '.data.marker == "synthetic-config"' >/dev/null
done
kube get --raw /api/v1/namespaces/matrix-audit/configmaps |
    jq -e '[.items[].metadata.name] | index("study-canary") != null' >/dev/null
docker exec "$cluster-control-plane" cat /var/log/matrix-audit/events.jsonl > "$scratch/audit.jsonl"
if ! jq -es '
    length == 1 and (.[0] |
        .apiVersion == "audit.k8s.io/v1" and .kind == "Event" and .level == "Metadata"
        and .stage == "ResponseComplete" and .verb == "get"
        and (.auditID | length > 0) and (.user.username | length > 0)
        and (.requestURI | split("?")[0]) == "/api/v1/namespaces/matrix-audit/configmaps/study-canary"
        and .objectRef.namespace == "matrix-audit" and .objectRef.resource == "configmaps"
        and .objectRef.name == "study-canary" and .responseStatus.code == 200
        and .requestReceivedTimestamp <= .stageTimestamp
        and (has("requestObject") or has("responseObject") | not))' "$scratch/audit.jsonl" >/dev/null; then
    echo 'The audit events differed from the expected metadata-only GET.' >&2
    jq -s 'map({apiVersion,kind,level,stage,verb,requestURI,objectRef,responseStatus,
        requestReceivedTimestamp,stageTimestamp,hasRequest:has("requestObject"),hasResponse:has("responseObject")})' \
        "$scratch/audit.jsonl" >&2
    exit 1
fi
echo 'The audit policy recorded the selected GET at ResponseComplete without bodies. LIST and the other namespace produced no event.'

extract_manifest immutable-container-filesystems
manifest="$scratch/immutable-container-filesystems.en-US.yaml"
probe=$(cat <<'PROBE'
if touch /tmp/matrix-canary 2>/dev/null; then
  printf '%s\n' 'root-write-succeeded'
else
  printf '%s\n' 'root-write-blocked'
fi
printf '%s\n' 'scratch-write-succeeded' > /scratch/result
cat /scratch/result
PROBE
)
kube label namespace matrix-immutable \
    pod-security.kubernetes.io/enforce=restricted pod-security.kubernetes.io/enforce-version=v1.37
kube create --dry-run=server --validate=strict -f "$manifest" -o json |
    jq -e --arg image "$study_image" --arg probe "$probe" '
        .kind == "Pod" and .metadata.namespace == "matrix-immutable"
        and .metadata.name == "immutable-filesystem"
        and .spec.restartPolicy == "Never" and .spec.automountServiceAccountToken == false
        and .spec.securityContext.runAsNonRoot and .spec.securityContext.runAsUser == 10001
        and .spec.securityContext.runAsGroup == 10001 and .spec.securityContext.fsGroup == 10001
        and .spec.securityContext.seccompProfile.type == "RuntimeDefault"
        and (.spec.initContainers // [] | length == 0)
        and .spec.volumes == [{name:"scratch",emptyDir:{sizeLimit:"8Mi"}}]
        and (.spec.containers | length == 1 and (.[0] |
            .name == "observer" and .image == $image and .imagePullPolicy == "Never"
            and .command == ["/bin/sh","-ec",($probe + "\n")] and (.args // [] | length == 0)
            and .securityContext.readOnlyRootFilesystem
            and .securityContext.allowPrivilegeEscalation == false
            and .securityContext.capabilities.drop == ["ALL"]
            and .volumeMounts == [{name:"scratch",mountPath:"/scratch"}]))' >/dev/null

platform=$(docker image inspect "$study_image" --format '{{.Os}}/{{.Architecture}}')
expected_manifest=$(docker image inspect --platform "$platform" "$study_image" --format '{{.Descriptor.Digest}}')
[[ $expected_manifest =~ ^sha256:[0-9a-f]{64}$ ]]
docker tag "$study_image" "$local_image"
docker image save --platform "$platform" --output "$scratch/image.tar" "$local_image"
expected_config=$(tar -xOf "$scratch/image.tar" "blobs/sha256/${expected_manifest#sha256:}" |
    jq -er '.config.digest | select(test("^sha256:[0-9a-f]{64}$"))')
kind load image-archive "$scratch/image.tar" --name "$cluster"

kube create --dry-run=client --validate=strict -f "$manifest" -o json |
    jq --arg image "$local_image" '.spec.containers[0].image = $image' > "$scratch/study.json"
kube create --validate=strict -f "$scratch/study.json"
jq '.metadata.name = "writable-control" | .spec.containers[0].securityContext.readOnlyRootFilesystem = false' \
    "$scratch/study.json" | kube create --validate=strict -f -
for name in immutable-filesystem writable-control; do
    kube wait --request-timeout=60s --timeout=50s -n matrix-immutable \
        --for='jsonpath={.status.phase}=Succeeded' "pod/$name"
done
observed_images=$(kube get pod -n matrix-immutable immutable-filesystem writable-control -o json |
    jq -c '[.items[].status.containerStatuses[] | select(.name == "observer") | .imageID]')
observed_digest=$(jq -er '
    map(split("@")[-1] | split("://")[-1])
    | select(length == 2 and .[0] == .[1]) | .[0] | select(test("^sha256:[0-9a-f]{64}$"))
' <<<"$observed_images")
if [[ $observed_digest != "$expected_manifest" && $observed_digest != "$expected_config" ]]; then
    # With an OCI archive, kind's containerd can report the imported index.
    docker exec "$cluster-control-plane" ctr --namespace k8s.io content get "$observed_digest" |
        jq -e --arg manifest "$expected_manifest" --arg os "${platform%/*}" --arg arch "${platform#*/}" '
            [.manifests[] | select(.platform.os == $os and .platform.architecture == $arch)]
            | length == 1 and .[0].digest == $manifest' >/dev/null
fi
[[ $(kube logs -n matrix-immutable immutable-filesystem -c observer) == $'root-write-blocked\nscratch-write-succeeded' ]]
[[ $(kube logs -n matrix-immutable writable-control -c observer) == $'root-write-succeeded\nscratch-write-succeeded' ]]
echo 'Both Pods ran the pinned platform image. The read-only root blocked a write accepted by the control, while both scratch volumes remained writable.'
