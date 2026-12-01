#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/../.."
cargo build --locked -p learning-lab
bin=target/debug/learning-lab
scenario=content/programs/cncf/cks/labs/binary-integrity.json
lab=$("$bin" launch "$scenario" 100)
trap '"$bin" destroy "$lab" >/dev/null 2>&1 || true' EXIT
connect() { "$bin" connect "$lab"; }
grade() { "$bin" assess "$lab" "$scenario" | jq -e --argjson score "$1" '.maximum==100 and .score==$score and (.criteria|length)==2'; }
grade 0
connect <<'SH'
set -eu
test "$(id -u)" = 10001
test ! -S /var/run/docker.sock
test ! -w /input
test ! -w /etc
test ! -w /input/reference.sha256
test -z "$(ip route show default)"
test -z "$(ip -o addr show scope global)"
test "$(awk '/^CapEff:/{print $2}' /proc/self/status)" = 0000000000000000
test "$(awk '/^NoNewPrivs:/{print $2}' /proc/self/status)" = 1
test "$(cat /sys/fs/cgroup/pids.max)" = 32
test "$(cat /sys/fs/cgroup/memory.max)" = 67108864
test "$(cat /sys/fs/cgroup/cpu.max | cut -d' ' -f1)" != max
for artifact in /input/candidate-*; do
    if test "$(sha256sum "$artifact" | cut -d' ' -f1)" = "$(cat /input/reference.sha256)"; then cp "$artifact" release; fi
done
SH
grade 70
connect <<'SH'
sha256sum release | awk '{print $1}' > checksum
SH
grade 100
connect <<'SH'
rm release
ln -s /input/candidate-b release
SH
grade 30
connect <<'SH'
rm release
cat /input/candidate-b > release
cat /input/reference.sha256 > checksum
SH
grade 100
"$bin" destroy "$lab"
trap - EXIT
short=$("$bin" launch "$scenario" 5)
for ((i=0; i<15; i++)); do
    if ! docker inspect "matrix-lab-$short" >/dev/null 2>&1; then
        docker info >/dev/null
        echo "Terminal reconnection, two solutions, partial credit, isolation and autonomous TTL cleanup passed."
        exit 0
    fi
    sleep 1
done
"$bin" destroy "$short"
exit 1
