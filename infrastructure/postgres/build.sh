#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")"
minor=${1:-17.12}
case "$minor" in
    17.12) digest=223efeb196329b55b3b9a13db144956411dbc18e727e59f681c3e0aede6475cf ;;
    17.11) digest=ff87138949ad9a46f32ff23bd6852b52ce024a13dffe9b4087be98292cdd3b4f ;;
    *) echo "Unsupported minor version: $minor" >&2; exit 1 ;;
esac
case "$(docker info --format '{{.Architecture}}')" in
    aarch64|arm64) arch=arm64 ;;
    x86_64|amd64) arch=amd64 ;;
    *) echo "Unsupported Docker architecture" >&2; exit 1 ;;
esac
context=$(mktemp -d)
trap 'rm -rf "$context"' EXIT
cp Dockerfile init.sql "$context/"
while read -r checksum path; do
    file=$(basename "$path")
    curl -fsSL --retry 3 "https://apt.postgresql.org/pub/repos/apt/$path" -o "$context/$file" ||
        curl -fsSL --retry 3 "https://apt-archive.postgresql.org/pub/repos/apt/$path" -o "$context/$file"
    echo "$checksum  $file" >> "$context/checksums"
done < "$minor-$arch.lock"
docker build --platform "linux/$arch" --build-arg "PG_BASE=postgres:$minor-trixie@sha256:$digest" \
    -t "matrix-learning-postgres:$minor" "$context"
