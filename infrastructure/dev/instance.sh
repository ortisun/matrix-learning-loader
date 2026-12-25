# shellcheck shell=bash
# shellcheck disable=SC2034 # Sourced by up.sh and verify-instance.sh.
# Local instance configuration shared by the launcher and its smoke tests.
configure_instance() {
    local prefix=matrix-dev
    state=infrastructure/dev/.state
    if [[ -n ${MATRIX_DEV_INSTANCE_PORT+x} ]]; then
        # Reject malformed values before arithmetic, paths or a possible reset.
        if [[ ! $MATRIX_DEV_INSTANCE_PORT =~ ^[1-9][0-9]{3,4}$ ]] ||
           ((MATRIX_DEV_INSTANCE_PORT < 1024 || MATRIX_DEV_INSTANCE_PORT > 65529)); then
            echo 'MATRIX_DEV_INSTANCE_PORT must be an integer from 1024 to 65529.' >&2
            return 1
        fi
        public_port=$MATRIX_DEV_INSTANCE_PORT
        prefix="matrix-dev-$public_port"
        state="$state/instances/$public_port"
        app_port=$((public_port + 1))
        gateway_port=$((public_port + 2))
        excalidraw_port=$((public_port + 3))
        drawio_port=$((public_port + 4))
        bpmn_port=$((public_port + 5))
        db_port=$((public_port + 6))
    else
        db_port=${MATRIX_DEV_DB_PORT:-55432}
        public_port=${MATRIX_DEV_PORT:-3330}
        app_port=3001
        gateway_port=3002
        excalidraw_port=${MATRIX_DEV_EXCALIDRAW_PORT:-3340}
        drawio_port=${MATRIX_DEV_DRAWIO_PORT:-3341}
        bpmn_port=${MATRIX_DEV_BPMN_PORT:-3342}
    fi
    logs=$state/logs
    container=$prefix-postgres
    volume=$prefix-data
    editors=("$prefix-excalidraw" "$prefix-drawio" "$prefix-bpmn")
}
