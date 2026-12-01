#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/../.."

cargo build --locked -p learning-lab
bin=target/debug/learning-lab
scenario=content/programs/cncf/cks/labs/staging-integrity-troubleshooting.json
lab=
trap 'if [[ -n $lab ]]; then "$bin" destroy "$lab" >/dev/null 2>&1 || true; fi' EXIT

grade() {
    "$bin" assess "$lab" "$scenario" | jq -e --argjson score "$1" \
        '.maximum==100 and .score==$score and (.criteria|length)==2' >/dev/null
}

remove() {
    local container="matrix-lab-$lab"
    local volume
    volume=$(docker inspect -f '{{range .Mounts}}{{if eq .Destination "/work"}}{{.Name}}{{end}}{{end}}' "$container")
    [[ -n $volume ]]
    "$bin" destroy "$lab"
    docker info >/dev/null
    ! docker inspect --type container "$container" >/dev/null 2>&1
    ! docker volume inspect "$volume" >/dev/null 2>&1
    lab=
}

random_seed=$(uuidgen | tr '[:upper:]' '[:lower:]')
for last in 0 1; do
    attempt="${random_seed%?}$last"
    expected=30
    if [[ $last == 1 ]]; then expected=70; fi
    lab=$("$bin" launch "$scenario" 120 "$attempt")
    [[ $lab == "$attempt" ]]
    grade "$expected"
    "$bin" connect "$lab" <<'SH'
set -eu
test "$(id -u)" = 10001
test ! -w /input
test ! -w /input/.matrix-initial-work-ready
test ! -w /input/.matrix-initial-work-lock
test ! -S /var/run/docker.sock
test -z "$(ip route show default)"
test -w /work/release && test -w /work/checksum
cp /input/candidate-a release
sha256sum release | cut -d' ' -f1 > checksum
SH
    grade 0
    if [[ $last == 0 ]]; then
        "$bin" connect "$lab" <<'SH'
set -eu
approved=$(cat /input/reference.sha256)
for candidate in /input/candidate-*; do
    if [ "$(sha256sum "$candidate" | cut -d' ' -f1)" = "$approved" ]; then
        cp "$candidate" release
        sha256sum release | cut -d' ' -f1 > checksum
    fi
done
SH
    else
        "$bin" connect "$lab" <<'SH'
set -eu
approved=$(cat /input/reference.sha256)
for candidate in /input/candidate-*; do
    if [ "$(sha256sum "$candidate" | cut -d' ' -f1)" = "$approved" ]; then
        cat "$candidate" > repaired
        mv repaired release
        printf '%s\n' "$approved" > checksum
    fi
done
SH
    fi
    grade 100
    remove
    lab=$("$bin" launch "$scenario" 120 "$attempt")
    grade "$expected"
    remove
done
echo 'Both seeded troubleshooting faults reproduced after cleanup. Incorrect repairs earned 0/100 and alternative corrections earned 100/100.'
