#!/usr/bin/env bash
# Opt-in semantic retrieval acceptance using a pinned local Ollama model.
set -euo pipefail

here=$(cd "$(dirname "$0")" && pwd)
root=$(cd "$here/../.." && pwd)
image='ollama/ollama:0.40.19@sha256:7e8c7ba387b11b09dcce1eff1118b1ab433564ed263434a7730c209f2ee346f4'
expected_version='0.40.19'
model='paraphrase-multilingual:278m'
model_digest='ba13c2e06707cde2895d11e3c6e7905685edcca25861b93ccf15f692256e4339'
dimensions=768
container=
owned=0
origin=

usage() {
    echo "Usage: $0 [--origin http://127.0.0.1:PORT]" >&2
    echo "Without --origin, starts and owns a disposable pinned Ollama fixture." >&2
}

cleanup() {
    cleanup_status=$?
    trap - EXIT
    if [[ $owned == 1 && -n $container ]]; then
        docker rm -fv "$container" >/dev/null 2>&1 || true
    fi
    exit "$cleanup_status"
}
trap cleanup EXIT

if [[ $# == 2 && $1 == --origin ]]; then
    origin=${2%/}
elif [[ $# != 0 ]]; then
    usage
    exit 2
fi

if [[ -n $origin ]]; then
    if [[ ! $origin =~ ^http://127\.0\.0\.1:([1-9][0-9]{0,4})$ ]] ||
       (( ${BASH_REMATCH[1]:-0} > 65535 )); then
        echo "--origin must be an explicit loopback HTTP origin with a valid port" >&2
        exit 2
    fi
else
    container="matrix-retrieval-ollama-$(uuidgen | tr '[:upper:]' '[:lower:]')"
    owned=1
    docker run -d --network bridge --name "$container" \
        -p 127.0.0.1::11434 \
        --mount type=volume,destination=/root/.ollama \
        -e OLLAMA_NO_CLOUD=1 -e OLLAMA_NUM_PARALLEL=1 \
        "$image" >/dev/null
    port=$(docker port "$container" 11434/tcp | sed -nE 's/^127\.0\.0\.1:([0-9]+)$/\1/p')
    if [[ -z $port ]]; then
        echo "Pinned Ollama fixture did not receive a loopback port" >&2
        exit 1
    fi
    origin="http://127.0.0.1:$port"
fi

version=
for ((server_attempt=0; server_attempt<90; server_attempt++)); do
    if version_payload=$(curl --noproxy '*' -fsS --max-time 2 "$origin/api/version" 2>/dev/null) &&
       version=$(jq -er '.version | strings' <<<"$version_payload" 2>/dev/null); then
        break
    fi
    sleep 1
done
if [[ $version != "$expected_version" ]]; then
    echo "Expected Ollama $expected_version at $origin, found ${version:-unavailable}" >&2
    exit 1
fi

if [[ $owned == 1 ]]; then
    pulled=0
    for pull_attempt in 1 2 3; do
        if docker exec "$container" ollama pull "$model"; then
            pulled=1
            break
        fi
        if (( pull_attempt < 3 )); then sleep $((pull_attempt * 2)); fi
    done
    if [[ $pulled != 1 ]]; then
        echo "Failed to pull $model after three attempts" >&2
        exit 1
    fi
fi

tags=$(curl --noproxy '*' -fsS --max-time 10 "$origin/api/tags")
if ! jq -e --arg model "$model" --arg digest "$model_digest" --argjson dimensions "$dimensions" '
    [.models[]? | select(
        (.name == $model or .model == $model)
        and .digest == $digest
        and .details.embedding_length == $dimensions
        and (.capabilities | index("embedding")) != null
    )] | length == 1
' >/dev/null <<<"$tags"; then
    echo "Ollama model tag, full manifest digest, capability, or dimensions did not match" >&2
    exit 1
fi

export VERIFY_RETRIEVAL_SEMANTIC=1
export RETRIEVAL_OLLAMA_ORIGIN="$origin"
export TEST_EMBEDDING_MODEL="$model"
export TEST_EMBEDDING_DIGEST="$model_digest"
export TEST_EMBEDDING_DIMENSIONS="$dimensions"

"$root/infrastructure/web/verify.sh"
