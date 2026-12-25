#!/usr/bin/env bash
# Exercise both layouts without starting or removing any containers.
set -euo pipefail
cd "$(dirname "$0")/../.."
source infrastructure/dev/instance.sh

unset MATRIX_DEV_INSTANCE_PORT MATRIX_DEV_PORT MATRIX_DEV_DB_PORT
unset MATRIX_DEV_EXCALIDRAW_PORT MATRIX_DEV_DRAWIO_PORT MATRIX_DEV_BPMN_PORT
configure_instance
[[ $state == infrastructure/dev/.state && $logs == "$state/logs" ]]
[[ $volume == matrix-dev-data && $container == matrix-dev-postgres ]]
[[ "${editors[*]}" == "matrix-dev-excalidraw matrix-dev-drawio matrix-dev-bpmn" ]]
[[ "$public_port $app_port $gateway_port $excalidraw_port $drawio_port $bpmn_port $db_port" == "3330 3001 3002 3340 3341 3342 55432" ]]

MATRIX_DEV_PORT=5010 MATRIX_DEV_DB_PORT=5011 MATRIX_DEV_DRAWIO_PORT=5012
configure_instance
[[ "$public_port $db_port $drawio_port" == "5010 5011 5012" ]]

MATRIX_DEV_INSTANCE_PORT=3350
configure_instance
[[ $state == infrastructure/dev/.state/instances/3350 && $logs == "$state/logs" ]]
[[ $volume == matrix-dev-3350-data && $container == matrix-dev-3350-postgres ]]
[[ "${editors[*]}" == "matrix-dev-3350-excalidraw matrix-dev-3350-drawio matrix-dev-3350-bpmn" ]]
[[ "$public_port $app_port $gateway_port $excalidraw_port $drawio_port $bpmn_port $db_port" == "3350 3351 3352 3353 3354 3355 3356" ]]

for MATRIX_DEV_INSTANCE_PORT in 1024 65529; do
    configure_instance
    [[ $((public_port + 6)) == "$db_port" ]]
done
for MATRIX_DEV_INSTANCE_PORT in '' 1023 65530 100000 03350 '3350+1' '../3350' 'a[0]'; do
    if configure_instance 2>/dev/null; then
        echo "Invalid instance accepted: $MATRIX_DEV_INSTANCE_PORT" >&2
        exit 1
    fi
done
echo 'Local instance configuration passed.'
