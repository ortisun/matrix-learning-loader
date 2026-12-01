#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/../.."

# Point this at a dedicated test daemon when available. Without an override, the
# preflight below refuses to run while another correctly named owned lab exists.
if [[ -n ${LAB_REAPER_TEST_DOCKER_CONTEXT:-} ]]; then
    unset DOCKER_HOST
    export DOCKER_CONTEXT=$LAB_REAPER_TEST_DOCKER_CONTEXT
fi

cargo build --locked -p learning-lab
lab=target/debug/learning-lab
reaper=target/debug/lab-reaper
scenario=content/programs/cncf/cks/labs/binary-integrity.json
image=alpine@sha256:f59abe656b692d901e184be3445e084786602108599d2a51d229c0f5a48c71bf
owner=learning.platform.provider=container-v1

expired_id=
spared_id=
decoy_name=
expired_volume=
spared_volume=

cleanup() {
    set +e
    if [[ -n $expired_id ]]; then "$lab" destroy "$expired_id" >/dev/null 2>&1; fi
    if [[ -n $spared_id ]]; then "$lab" destroy "$spared_id" >/dev/null 2>&1; fi
    if [[ -n $decoy_name ]]; then docker rm -fv "$decoy_name" >/dev/null 2>&1; fi
    if [[ -n $expired_volume ]]; then docker volume rm "$expired_volume" >/dev/null 2>&1; fi
    if [[ -n $spared_volume ]]; then docker volume rm "$spared_volume" >/dev/null 2>&1; fi
}
trap cleanup EXIT

docker info >/dev/null
docker image inspect "$image" >/dev/null

assert_no_foreign_lab() {
    local container name attempt deadline
    while read -r container; do
        if [[ -z $container ]]; then continue; fi
        name=$(docker inspect -f '{{.Name}}' "$container")
        attempt=$(docker inspect -f '{{index .Config.Labels "learning.platform.attempt"}}' "$container")
        deadline=$(docker inspect -f '{{index .Config.Labels "learning.platform.expires_unix"}}' "$container")
        if [[ $attempt =~ ^[0-9a-fA-F]{8}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{12}$ &&
              $deadline =~ ^[0-9]+$ && $name == "/matrix-lab-$attempt" ]]; then
            if [[ -n $expired_id && $name == "/matrix-lab-$expired_id" ]]; then continue; fi
            if [[ -n $spared_id && $name == "/matrix-lab-$spared_id" ]]; then continue; fi
            echo "Refusing to invoke the reaper with an unrelated valid lab on this Docker daemon: $name" >&2
            return 1
        fi
    done < <(docker ps -aq --filter "label=$owner")
}

run_reaper() {
    assert_no_foreign_lab
    unset DATABASE_URL LAB_WORKER_DB
    "$reaper" --once
}

# Refuse shared-daemon cleanup before creating any fixture.
assert_no_foreign_lab

# This live attempt proves that the reaper uses the absolute label deadline and
# does not remove every container carrying the provider label.
spared_id=$("$lab" launch "$scenario" 120)
spared_name="matrix-lab-$spared_id"
spared_volume=$(docker inspect -f '{{range .Mounts}}{{if eq .Destination "/work"}}{{.Name}}{{end}}{{end}}' "$spared_name")
[[ -n $spared_volume ]]
spared_deadline=$(docker inspect -f '{{index .Config.Labels "learning.platform.expires_unix"}}' "$spared_name")
[[ $spared_deadline =~ ^[0-9]+$ && $spared_deadline -gt $(date +%s) ]]

# This decoy has otherwise plausible, already-expired labels. Its deliberately
# wrong name must keep it outside the reaper's authority.
decoy_attempt=$(uuidgen | tr '[:upper:]' '[:lower:]')
decoy_name="matrix-lab-decoy-$decoy_attempt"
decoy_deadline=$(( $(date +%s) - 1 ))
docker create --pull=never --rm --name "$decoy_name" --network none --read-only \
    --user 65534:65534 --cap-drop ALL --security-opt no-new-privileges \
    --memory 16m --memory-swap 16m --pids-limit 16 \
    --label "$owner" \
    --label "learning.platform.attempt=$decoy_attempt" \
    --label "learning.platform.expires_unix=$decoy_deadline" \
    "$image" /bin/sleep 300 >/dev/null
docker start "$decoy_name" >/dev/null

# Pausing freezes the guest sleep process, so only the independent absolute
# deadline reaper can remove this runtime and its anonymous /work volume.
expired_id=$("$lab" launch "$scenario" 5)
expired_name="matrix-lab-$expired_id"
expired_volume=$(docker inspect -f '{{range .Mounts}}{{if eq .Destination "/work"}}{{.Name}}{{end}}{{end}}' "$expired_name")
[[ -n $expired_volume ]]
docker pause "$expired_name" >/dev/null
[[ $(docker inspect -f '{{.State.Paused}}' "$expired_name") == true ]]
[[ $(docker inspect -f '{{index .Config.Labels "learning.platform.attempt"}}' "$expired_name") == "$expired_id" ]]
deadline=$(docker inspect -f '{{index .Config.Labels "learning.platform.expires_unix"}}' "$expired_name")
[[ $deadline =~ ^[0-9]+$ ]]
[[ $(date +%s) -lt $deadline ]]
docker volume inspect "$expired_volume" >/dev/null

# An early pass is a no-op for valid unexpired labs and for the wrong-name decoy.
run_reaper
docker inspect "$expired_name" "$spared_name" "$decoy_name" >/dev/null

for ((attempt=0; attempt<100 && $(date +%s)<deadline; attempt++)); do sleep 0.1; done
[[ $(date +%s) -ge $deadline ]]
run_reaper

if docker inspect "$expired_name" >/dev/null 2>&1; then
    echo "Reaper left the overdue paused laboratory running" >&2
    exit 1
fi
if docker volume inspect "$expired_volume" >/dev/null 2>&1; then
    echo "Reaper left the overdue laboratory's anonymous volume behind" >&2
    exit 1
fi
docker inspect "$spared_name" "$decoy_name" >/dev/null

# Repeated reconciliation is idempotent and remains scoped to owned names.
run_reaper
docker inspect "$spared_name" "$decoy_name" >/dev/null

echo "Absolute-deadline reaping removed one paused lab and volume, spared an unexpired lab and wrong-name decoy, and repeated safely."
