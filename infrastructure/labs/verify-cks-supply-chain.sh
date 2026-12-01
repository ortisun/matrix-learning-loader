#!/usr/bin/env bash
# Builds and verifies the synthetic supply-chain examples from the CKS lessons.
set -euo pipefail
umask 077
cd "$(dirname "$0")/../.."

cosign_bin=${COSIGN_BIN:-cosign}
if [[ $("$cosign_bin" version --json | jq -er '.gitVersion') != v3.1.6 ]]; then
    echo 'Cosign v3.1.6 is required for this exercise.' >&2
    exit 1
fi
scratch=$(mktemp -d)
run="cks-supply-$(uuidgen | tr '[:upper:]' '[:lower:]' | cut -c 1-12)"
base='alpine@sha256:f59abe656b692d901e184be3445e084786602108599d2a51d229c0f5a48c71bf'
local_base="alpine:$run"
builder_image="matrix-cks-build:$run"
runtime_image="matrix-cks-runtime:$run"
cleanup() {
    docker image rm "$runtime_image" "$builder_image" "$local_base" >/dev/null 2>&1 || true
    rm -rf -- "$scratch"
}
trap cleanup EXIT
mkdir "$scratch/context"

extract_example() {
    local lesson=$1 language=$2 path=$3 locale
    for locale in en-US pt-BR; do
        jq -r .body "content/programs/cncf/cks/lessons/$lesson.$locale.json" | awk -v language="$language" '
            $0 == "```" language && !opened { opened=1; next }
            $0 == "```" && opened && !closed { closed=1; next }
            opened && !closed { print }
            END { if (!closed) exit 1 }
        ' > "$scratch/$lesson.$locale"
        [[ -s $scratch/$lesson.$locale ]]
    done
    cmp "$scratch/$lesson.en-US" "$scratch/$lesson.pt-BR"
    cp "$scratch/$lesson.en-US" "$path"
}

extract_example minimal-runtime-images dockerfile "$scratch/context/Dockerfile"
# The fixture executes only these known instructions in an empty build context.
cat > "$scratch/expected.Dockerfile" <<'DOCKERFILE'
ARG STUDY_BASE=alpine@sha256:f59abe656b692d901e184be3445e084786602108599d2a51d229c0f5a48c71bf
FROM ${STUDY_BASE} AS build
RUN mkdir -p /out && printf 'runtime-ready\n' > /out/ready.txt && printf 'build-scaffold\n' > /out/build-only.txt
FROM ${STUDY_BASE}
COPY --from=build /out/ready.txt /study/ready.txt
USER 10001:10001
CMD ["/bin/cat","/study/ready.txt"]
DOCKERFILE
sed '/^[[:space:]]*$/d; /^[[:space:]]*#/d' "$scratch/context/Dockerfile" |
    cmp - "$scratch/expected.Dockerfile"
# A Dockerfile parser directive can affect build behavior even when commented.
cp "$scratch/expected.Dockerfile" "$scratch/context/Dockerfile"

platform=$(docker image inspect "$base" --format '{{.Os}}/{{.Architecture}}')
docker tag "$base" "$local_base"
build() {
    docker buildx build --load --pull=false --network none --no-cache --platform "$platform" \
        --build-arg "STUDY_BASE=$local_base" "$@" "$scratch/context"
}
build --target build --provenance=false --tag "$builder_image"
build --provenance=mode=min,version=v1 --tag "$runtime_image" \
    --output "type=oci,dest=$scratch/runtime.tar"

run_image() {
    docker run --rm --pull=never --network none --read-only --cap-drop ALL \
        --security-opt no-new-privileges "$@"
}
[[ $(run_image --entrypoint /bin/cat "$builder_image" /out/build-only.txt) == build-scaffold ]]
[[ $(run_image "$runtime_image") == runtime-ready ]]
# Evaluate the user and group inside the running image.
# shellcheck disable=SC2016
run_image --entrypoint /bin/sh "$runtime_image" -c '
    test "$(id -u):$(id -g)" = 10001:10001 &&
    test ! -e /out/build-only.txt && test ! -e /study/build-only.txt
'
echo 'The final image ran as UID:GID 10001:10001 and contained the selected output. The build-only marker stayed in the build stage.'

read_oci_blob() {
    local digest=$1 destination=$2
    [[ $digest =~ ^sha256:[0-9a-f]{64}$ ]]
    tar -xOf "$scratch/runtime.tar" "blobs/sha256/${digest#sha256:}" > "$destination"
    [[ $(openssl dgst -sha256 -r "$destination" | awk '{print $1}') == "${digest#sha256:}" ]]
}
index=$(tar -xOf "$scratch/runtime.tar" index.json |
    jq -er '.manifests | select(length == 1) | .[0].digest')
read_oci_blob "$index" "$scratch/oci-index.json"
image_manifest=$(jq -er --arg os "${platform%/*}" --arg architecture "${platform#*/}" '
    [.manifests[] | select(.platform.os == $os and .platform.architecture == $architecture)]
    | select(length == 1) | .[0].digest' "$scratch/oci-index.json")
read_oci_blob "$image_manifest" "$scratch/image-manifest.json"
attestation=$(jq -er --arg manifest "$image_manifest" '
    [.manifests[] | select(.annotations["vnd.docker.reference.type"] == "attestation-manifest"
        and .annotations["vnd.docker.reference.digest"] == $manifest)]
    | select(length == 1) | .[0].digest' "$scratch/oci-index.json")
read_oci_blob "$attestation" "$scratch/attestation-manifest.json"
statement=$(jq -er '
    [.layers[] | select(.mediaType == "application/vnd.in-toto+json"
        and .annotations["in-toto.io/predicate-type"] == "https://slsa.dev/provenance/v1")]
    | select(length == 1) | .[0].digest' "$scratch/attestation-manifest.json")
read_oci_blob "$statement" "$scratch/provenance.json"
jq -e --arg subject "${image_manifest#sha256:}" --arg base "${base##*sha256:}" '
    ._type == "https://in-toto.io/Statement/v1" and .predicateType == "https://slsa.dev/provenance/v1"
    and (.subject | length == 1 and .[0].digest.sha256 == $subject)
    and any(.predicate.buildDefinition.resolvedDependencies[]; .digest.sha256 == $base)
' "$scratch/provenance.json" >/dev/null
echo 'The SLSA v1 statement matched the OCI platform manifest and recorded the pinned base as a dependency.'

extract_example trusted-artifact-origins json "$scratch/subject.json"
jq -e '. == {artifact:"study-bundle.txt",revision:1,classification:"synthetic"}' "$scratch/subject.json" >/dev/null
COSIGN_PASSWORD=$(openssl rand -hex 24)
export COSIGN_PASSWORD
run_cosign() (
    export HTTP_PROXY=http://127.0.0.1:1 HTTPS_PROXY=http://127.0.0.1:1 NO_PROXY=
    unset http_proxy https_proxy no_proxy
    "$cosign_bin" --timeout=10s "$@"
)
run_cosign generate-key-pair --output-key-prefix "$scratch/publisher" >/dev/null 2>&1
run_cosign generate-key-pair --output-key-prefix "$scratch/other" >/dev/null 2>&1
run_cosign signing-config create --out "$scratch/signing.json"
run_cosign trusted-root create --out "$scratch/trusted.json"
run_cosign sign-blob --yes --oidc-disable-ambient-providers --key "$scratch/publisher.key" \
    --signing-config "$scratch/signing.json" --bundle "$scratch/bundle.json" "$scratch/subject.json" >/dev/null
# The synthetic local-key fixture has no transparency log. The default check below still requires one.
verify_local_fixture() {
    run_cosign verify-blob --insecure-ignore-tlog --trusted-root "$scratch/trusted.json" \
        --key "$1" --bundle "$scratch/bundle.json" "$2"
}
verify_local_fixture "$scratch/publisher.pub" "$scratch/subject.json"
jq '.revision = 2' "$scratch/subject.json" > "$scratch/modified.json"
if verify_local_fixture "$scratch/publisher.pub" "$scratch/modified.json" >"$scratch/modified.log" 2>&1; then
    echo 'Signature verification accepted the modified fixture.' >&2
    exit 1
fi
if verify_local_fixture "$scratch/other.pub" "$scratch/subject.json" >"$scratch/other.log" 2>&1; then
    echo 'Signature verification accepted the wrong publisher key.' >&2
    exit 1
fi
if run_cosign verify-blob --trusted-root "$scratch/trusted.json" --key "$scratch/publisher.pub" \
    --bundle "$scratch/bundle.json" "$scratch/subject.json" >"$scratch/transparency.log" 2>&1; then
    echo 'Default verification accepted a bundle without transparency evidence.' >&2
    exit 1
fi
grep -Fq 'failed to verify log inclusion' "$scratch/transparency.log"
echo 'Local-key verification accepted the original fixture and rejected modified bytes and a different signer. Default verification required transparency evidence.'
