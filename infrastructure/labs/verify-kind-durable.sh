#!/usr/bin/env bash
# Verify that a supervised Kind capture is durable, scoped, and replay-graded.
set -euo pipefail
umask 077
cd "$(dirname "$0")/../.."

postgres_image=${1:-matrix-learning-postgres:17.12}
worker=${LAB_WORKER_BIN:-target/debug/lab-worker}
scenario=${KIND_DURABLE_SCENARIO:-content/programs/cncf/cks/labs/namespace-configmap-reader.json}
kind_bin=${KIND_BIN:-kind}
docker_bin=${DOCKER_BIN:-docker}
jq_bin=${JQ_BIN:-jq}
timeout_bin=${TIMEOUT_BIN:-timeout}
node_image='kindest/node:v1.37.0@sha256:a1ed56cfb0e7b93589bdf97c8cd566405a265939e3620fc4f5de89adff580ae5'
scratch=$(mktemp -d)
pg_name="matrix-kind-durable-$(uuidgen | tr '[:upper:]' '[:lower:]')"
password=$(openssl rand -hex 24)
learner_token=$(openssl rand -hex 32)
other_token=$(openssl rand -hex 32)
tenant_id='81000000-0000-4000-8000-000000000001'
learner_id='81000000-0000-4000-8000-000000000011'
other_learner_id='81000000-0000-4000-8000-000000000012'
edition_id='81000000-0000-4000-8000-000000000021'
scenario_id='81000000-0000-4000-8000-000000000031'
attempt_id='81000000-0000-4000-8000-000000000041'
lease_attempt_id='81000000-0000-4000-8000-000000000042'
managed_cluster=
capture_pid=
export KIND_EXPERIMENTAL_PROVIDER=docker
unset WORKER_METRICS_DATABASE_URL WORKER_METRICS_INTERVAL_SECONDS

kind_call() { "$timeout_bin" -k 2s 15s "$kind_bin" "$@"; }
docker_call() { "$timeout_bin" -k 2s 15s "$docker_bin" "$@"; }
cluster_exists() { kind_call get clusters 2>/dev/null | grep -Fxq -- "$1"; }

cleanup() {
    local status=$?
    set +e
    if [[ -n $capture_pid ]] && kill -0 "$capture_pid" 2>/dev/null; then
        kill -TERM "$capture_pid" 2>/dev/null || true
        for _ in $(seq 1 100); do
            kill -0 "$capture_pid" 2>/dev/null || break
            sleep 0.1
        done
        kill -KILL "$capture_pid" 2>/dev/null || true
        wait "$capture_pid" 2>/dev/null || true
    fi
    # Only the exact cluster announced by this worker is eligible for fallback
    # cleanup. Never sweep another test's Kind nodes or Docker containers.
    if [[ -n $managed_cluster ]] && cluster_exists "$managed_cluster"; then
        "$timeout_bin" -k 2s 45s "$kind_bin" delete cluster \
            --name "$managed_cluster" --kubeconfig "$scratch/fallback-kubeconfig" \
            >/dev/null 2>&1 || true
    fi
    docker_call container rm --force --volumes "$pg_name" >/dev/null 2>&1 || true
    rm -rf -- "$scratch"
    return "$status"
}
trap cleanup EXIT

for command in "$docker_bin" "$kind_bin" "$jq_bin" "$timeout_bin" openssl uuidgen cargo; do
    command -v "$command" >/dev/null
done
[[ -r $scenario ]]
[[ $(kind_call version | awk 'NR == 1 {print $2}') == v0.33.0 ]]
docker_call info >/dev/null
docker_call image inspect "$node_image" >/dev/null
"$jq_bin" -e '
    .format == "kubernetes-scoped-role/v1"
    and .id == "namespace-configmap-reader"
    and .version == 1
    and .objective == "cluster-hardening-1"
' "$scenario" >/dev/null

cargo build --locked --offline -p lab-worker
[[ -x $worker ]]
printf '%s\n' '{"rules":[{"resources":["configmaps"],"verbs":["get","list"]}]}' \
    > "$scratch/policy.json"
printf '%s\n' '{"rules":[{"resources":["configmaps"],"verbs":["get"]}]}' \
    > "$scratch/changed-policy.json"
mkdir "$scratch/empty-path"

docker_call run -d --name "$pg_name" -p 127.0.0.1::5432 \
    -e POSTGRES_PASSWORD="$password" "$postgres_image" >/dev/null
db() { "$docker_bin" exec -i "$pg_name" psql -XqAt -v ON_ERROR_STOP=1 -U postgres "$@"; }
login_db() {
    local role=$1
    shift
    "$docker_bin" exec -e PGPASSWORD="$password" -i "$pg_name" \
        psql -h 127.0.0.1 -XqAt -v ON_ERROR_STOP=1 -U "$role" -d postgres "$@"
}
wait_for_postgres() {
    for _ in $(seq 1 60); do
        if [[ $(db -c 'SELECT 1' 2>/dev/null) == 1 ]]; then
            return 0
        fi
        sleep 1
    done
    echo 'PostgreSQL did not become ready for the supervised Kind drill.' >&2
    return 1
}
wait_for_postgres
for migration in migrations/*.sql; do db < "$migration"; done
scenario_document=$("$jq_bin" -c . "$scenario")
db -v pw="$password" -v learner_token="$learner_token" -v other_token="$other_token" \
    -v scenario_document="$scenario_document" \
    < tests/sql/supervised-kubernetes-durability.sql

dbport=$(docker_call port "$pg_name" 5432/tcp | awk -F: 'NR == 1 {print $NF}')
registration_database="postgres://kind_durable_registration:$password@127.0.0.1:$dbport/postgres"
capture_database="postgres://kind_durable_capture:$password@127.0.0.1:$dbport/postgres"
grade_database="postgres://kind_durable_grade:$password@127.0.0.1:$dbport/postgres"
request_attempt() {
    local requested_id=$1 policy_file=$2
    DATABASE_URL="$registration_database" MATRIX_SESSION_TOKEN="$learner_token" \
        "$worker" --request-kubernetes "$requested_id" "$edition_id" "$scenario_id" "$policy_file"
}

# A role with schema visibility but no function grant cannot create work.
if login_db kind_durable_denied -v token="$learner_token" -v attempt="$attempt_id" \
    -v edition="$edition_id" -v scenario="$scenario_id" \
    -v policy="$("$jq_bin" -c . "$scratch/policy.json")" <<'SQL' \
    >"$scratch/denied.out" 2>"$scratch/denied.err"
SELECT simulation.request_supervised_kubernetes_lab(
 :'token',:'attempt'::uuid,:'edition'::uuid,:'scenario'::uuid,:'policy'::jsonb
);
SQL
then
    echo 'A role without the registration grant created supervised work.' >&2
    exit 1
fi
[[ ! -s $scratch/denied.out ]]

# Exercise lease rotation and stale-token rejection without provisioning a
# second cluster. Terminally fail this alternate attempt before the real run.
[[ $(request_attempt "$lease_attempt_id" "$scratch/policy.json") == "$lease_attempt_id" ]]
lease_one=$(login_db kind_durable_capture -c \
    "SELECT lease_id FROM simulation.claim_supervised_kubernetes_capture() WHERE attempt_id='$lease_attempt_id'")
[[ $lease_one =~ ^[0-9a-f-]{36}$ ]]
db -c "UPDATE simulation.supervised_kubernetes_policy SET lease_issued_at=clock_timestamp()-interval '2 seconds',lease_expires_at=clock_timestamp()-interval '1 second',next_try=clock_timestamp() WHERE attempt_id='$lease_attempt_id'"
lease_two=$(login_db kind_durable_capture -c \
    "SELECT lease_id FROM simulation.claim_supervised_kubernetes_capture() WHERE attempt_id='$lease_attempt_id'")
[[ $lease_two =~ ^[0-9a-f-]{36}$ && $lease_two != "$lease_one" ]]
[[ $(login_db kind_durable_capture -c \
    "SELECT simulation.defer_supervised_kubernetes_capture('$lease_attempt_id','$lease_one')::int") == 0 ]]
[[ $(login_db kind_durable_capture -c \
    "SELECT simulation.defer_supervised_kubernetes_capture('$lease_attempt_id','$lease_two')::int") == 1 ]]
db -c "UPDATE simulation.supervised_kubernetes_policy SET next_try=clock_timestamp() WHERE attempt_id='$lease_attempt_id'"
lease_three=$(login_db kind_durable_capture -c \
    "SELECT lease_id FROM simulation.claim_supervised_kubernetes_capture() WHERE attempt_id='$lease_attempt_id'")
[[ $lease_three =~ ^[0-9a-f-]{36}$ && $lease_three != "$lease_two" ]]
[[ $(login_db kind_durable_capture -c \
    "SELECT simulation.defer_supervised_kubernetes_capture('$lease_attempt_id','$lease_three')::int") == 1 ]]
[[ $(db -c "SELECT a.state||'|'||p.capture_retries FROM simulation.attempt a JOIN simulation.supervised_kubernetes_policy p ON p.attempt_id=a.id WHERE a.id='$lease_attempt_id'") == 'failed|3' ]]

# The application adapter is the only learner-facing admission path. Exact
# replay is stable; changing a bound policy under the same request ID conflicts.
[[ $(request_attempt "$attempt_id" "$scratch/policy.json") == "$attempt_id" ]]
[[ $(request_attempt "$attempt_id" "$scratch/policy.json") == "$attempt_id" ]]
if request_attempt "$attempt_id" "$scratch/changed-policy.json" \
    >"$scratch/conflict.out" 2>"$scratch/conflict.err"; then
    echo 'A supervised request identifier was reused with changed policy.' >&2
    exit 1
fi
[[ $(db -c "SELECT state||'|'||execution_provider FROM simulation.attempt WHERE id='$attempt_id'") == 'capturing|kind-rbac' ]]
[[ $(db -c "SELECT count(*) FROM simulation.supervised_kubernetes_policy WHERE attempt_id='$attempt_id'") == 1 ]]
[[ $(db -c "SELECT (a.specification=s.specification)::int||'|'||(p.policy='$("$jq_bin" -c . "$scratch/policy.json")'::jsonb)::int FROM simulation.attempt a JOIN simulation.scenario s ON s.id=a.scenario_id JOIN simulation.supervised_kubernetes_policy p ON p.attempt_id=a.id WHERE a.id='$attempt_id'") == '1|1' ]]

# A legacy raw writer cannot attach default-container evidence to a Kind
# attempt (composite provider FK), nor bypass the Kind seal guard by tagging it.
if login_db kind_durable_legacy -c \
    "INSERT INTO simulation.submission(attempt_id,evidence,sealed_at) VALUES('$attempt_id','{}',clock_timestamp())" \
    >"$scratch/legacy-default.out" 2>"$scratch/legacy-default.err"; then
    echo 'A legacy writer attached default-container evidence to a Kind attempt.' >&2
    exit 1
fi
grep -Fq 'submission_attempt_execution_provider_fkey' "$scratch/legacy-default.err"
if login_db kind_durable_legacy -c \
    "INSERT INTO simulation.submission(attempt_id,evidence,sealed_at,execution_provider) VALUES('$attempt_id','{}',clock_timestamp(),'kind-rbac')" \
    >"$scratch/legacy-kind.out" 2>"$scratch/legacy-kind.err"; then
    echo 'A legacy writer bypassed the supervised Kind evidence seal.' >&2
    exit 1
fi
grep -Fq 'supervised Kubernetes evidence requires its seal function' \
    "$scratch/legacy-kind.err"
[[ $(db -c "SELECT count(*) FROM simulation.submission WHERE attempt_id='$attempt_id'") == 0 ]]

initial_clusters=$(kind_call get clusters 2>/dev/null | LC_ALL=C sort)
DATABASE_URL="$capture_database" \
    "$timeout_bin" -k 15s 300s "$worker" --kubernetes-capture-once \
    >"$scratch/capture.out" 2>"$scratch/capture.err" &
capture_pid=$!
for _ in $(seq 1 2400); do
    managed_cluster=$(sed -nE \
        's/^Capturing authorization on supervised cluster (matrix-lab-[0-9a-f]{32})$/\1/p' \
        "$scratch/capture.err" | LC_ALL=C sort -u)
    if [[ $(printf '%s\n' "$managed_cluster" | sed '/^$/d' | wc -l | tr -d ' ') == 1 ]]; then
        break
    fi
    managed_cluster=
    kill -0 "$capture_pid" 2>/dev/null || break
    sleep 0.05
done
if [[ -z $managed_cluster || ! $managed_cluster =~ ^matrix-lab-[0-9a-f]{32}$ ]]; then
    cat "$scratch/capture.err" >&2
    echo 'The capture worker did not announce one bounded Kind cluster.' >&2
    exit 1
fi
if printf '%s\n' "$initial_clusters" | grep -Fxq -- "$managed_cluster"; then
    echo 'The capture worker reused a preexisting Kind cluster.' >&2
    exit 1
fi
cluster_exists "$managed_cluster"
node_name="$managed_cluster-control-plane"
for _ in $(seq 1 200); do
    if docker_call inspect "$node_name" >"$scratch/node.json" 2>/dev/null; then break; fi
    kill -0 "$capture_pid" 2>/dev/null || break
    sleep 0.05
done
[[ -s $scratch/node.json ]]
# shellcheck disable=SC2016
"$jq_bin" -e --arg cluster "$managed_cluster" --arg image "$node_image" '
  length == 1
  and .[0].Config.Image == $image
  and .[0].Config.Labels["io.x-k8s.kind.cluster"] == $cluster
  and (.[0].HostConfig.PortBindings | keys == ["6443/tcp"])
  and .[0].HostConfig.PortBindings["6443/tcp"][0].HostIp == "127.0.0.1"
' "$scratch/node.json" >/dev/null
if ! wait "$capture_pid"; then
    cat "$scratch/capture.err" >&2
    exit 1
fi
capture_pid=
if cluster_exists "$managed_cluster" || docker_call inspect "$node_name" >/dev/null 2>&1; then
    echo 'The capture worker left its exact Kind runtime behind.' >&2
    exit 1
fi

[[ $(db -c "SELECT state||'|'||execution_provider||'|'||(cleaned_at IS NOT NULL)::int||'|'||(result IS NULL)::int FROM simulation.attempt WHERE id='$attempt_id'") == 'assessing|kind-rbac|1|1' ]]
[[ $(db -c "SELECT count(*) FROM simulation.submission WHERE attempt_id='$attempt_id'") == 1 ]]
db -c "SELECT evidence::text FROM simulation.submission WHERE attempt_id='$attempt_id'" \
    > "$scratch/evidence.json"
scenario_fingerprint=$(db -c "SELECT encode(digest(specification::text,'sha256'),'hex') FROM simulation.attempt WHERE id='$attempt_id'")
policy_fingerprint=$(db -c "SELECT encode(digest(policy::text,'sha256'),'hex') FROM simulation.supervised_kubernetes_policy WHERE attempt_id='$attempt_id'")
# shellcheck disable=SC2016
"$jq_bin" -e --arg cluster "$managed_cluster" --arg scenario_hash "$scenario_fingerprint" \
    --arg policy_hash "$policy_fingerprint" '
  keys == ["cluster","fingerprint","format","observations","policy_fingerprint",
           "role_binding","role_revision","role_uid","scenario","server_version",
           "subject","version"]
  and .format == "kubernetes-sar/submission-v1"
  and .scenario == "namespace-configmap-reader" and .version == 1
  and .fingerprint == $scenario_hash and .policy_fingerprint == $policy_hash
  and .server_version == "v1.37.0" and .cluster == $cluster
  and (.observations | length == 24)
  and ([.observations[] | [.scope,.resource,.verb]] | unique | length == 24)
  and ([.. | objects | keys[]]
       | all(. != "score" and (test("^(key|token|kubeconfig|credential)$";"i") | not)))
' "$scratch/evidence.json" >/dev/null
capture_snapshot=$(db -c "SELECT encode(digest(evidence::text,'sha256'),'hex')||'|'||sealed_at::text||'|'||accepted_at::text FROM simulation.submission WHERE attempt_id='$attempt_id'")
if login_db kind_durable_capture -c \
    "UPDATE simulation.submission SET evidence='{}' WHERE attempt_id='$attempt_id'" \
    >"$scratch/evidence-update.out" 2>"$scratch/evidence-update.err"; then
    echo 'The capture role mutated sealed common evidence.' >&2
    exit 1
fi

# Move only the fixture deadline after sealing. A new grade process must finish
# this expired attempt from persisted evidence after restarting PostgreSQL.
db -c "UPDATE simulation.attempt SET expires_at=clock_timestamp()
       WHERE id='$attempt_id' AND state='assessing'"
[[ $(db -c "SELECT state='assessing' AND sealed_at<=expires_at AND expires_at<=clock_timestamp()
             FROM simulation.attempt JOIN simulation.submission ON attempt_id=id WHERE id='$attempt_id'") == t ]]
docker_call restart "$pg_name" >/dev/null
wait_for_postgres
dbport=$(docker_call port "$pg_name" 5432/tcp | awk -F: 'NR == 1 {print $NF}')
registration_database="postgres://kind_durable_registration:$password@127.0.0.1:$dbport/postgres"
capture_database="postgres://kind_durable_capture:$password@127.0.0.1:$dbport/postgres"
grade_database="postgres://kind_durable_grade:$password@127.0.0.1:$dbport/postgres"
[[ $(db -c "SELECT encode(digest(evidence::text,'sha256'),'hex')||'|'||sealed_at::text||'|'||accepted_at::text FROM simulation.submission WHERE attempt_id='$attempt_id'") == "$capture_snapshot" ]]
if cluster_exists "$managed_cluster" || docker_call inspect "$node_name" >/dev/null 2>&1; then
    echo 'A capture runtime reappeared before replay grading.' >&2
    exit 1
fi
# The grade process receives no executable search path.
PATH="$scratch/empty-path" DATABASE_URL="$grade_database" \
    "$worker" --kubernetes-grade-once >"$scratch/grade.out" 2>"$scratch/grade.err"
[[ $(db -c "SELECT state||'|'||execution_provider FROM simulation.attempt WHERE id='$attempt_id'") == 'completed|kind-rbac' ]]
db -c "SELECT result::text FROM simulation.attempt WHERE id='$attempt_id'" > "$scratch/result.json"
"$jq_bin" -e '
  keys == ["criteria","evaluator","maximum","scenario","score","version"]
  and .scenario == "namespace-configmap-reader" and .version == 1
  and .evaluator == "kubernetes-sar/1" and .score == 100 and .maximum == 100
  and .criteria == [
    {"path":"get-configmaps","earned":50,"possible":50},
    {"path":"list-configmaps","earned":30,"possible":30},
    {"path":"scoped-least-privilege","earned":20,"possible":20}
  ]
' "$scratch/result.json" >/dev/null

owner_projection=$(login_db kind_durable_reader -v tenant="$tenant_id" -v learner="$learner_id" <<'SQL'
SELECT set_config('learning.tenant', :'tenant', false) AS tenant_setting \gset
SELECT set_config('learning.user', :'learner', false) AS learner_setting \gset
SELECT count(*)||'|'||min(result->>'score')||'|'||min(result->>'maximum')
FROM simulation.my_practical_evidence;
SQL
)
[[ $owner_projection == '1|100|100' ]]
other_projection=$(login_db kind_durable_reader -v tenant="$tenant_id" \
    -v learner="$other_learner_id" <<'SQL'
SELECT set_config('learning.tenant', :'tenant', false) AS tenant_setting \gset
SELECT set_config('learning.user', :'learner', false) AS learner_setting \gset
SELECT count(*) FROM simulation.my_practical_evidence;
SQL
)
[[ $other_projection == 0 ]]
if login_db kind_durable_reader -c \
    "SELECT evidence FROM simulation.submission WHERE attempt_id='$attempt_id'" \
    >"$scratch/private.out" 2>"$scratch/private.err"; then
    echo 'The scoped recovery reader obtained private Kubernetes evidence.' >&2
    exit 1
fi

# A no-work retry is a pure replay-safe no-op, and exact learner replay cannot
# create another policy, submission, or grade.
final_snapshot=$(db -c "SELECT encode(digest((a.result::text||s.evidence::text),'sha256'),'hex')||'|'||s.accepted_at::text FROM simulation.attempt a JOIN simulation.submission s ON s.attempt_id=a.id WHERE a.id='$attempt_id'")
PATH="$scratch/empty-path" DATABASE_URL="$grade_database" \
    "$worker" --kubernetes-grade-once >"$scratch/grade-retry.out" 2>"$scratch/grade-retry.err"
[[ $(request_attempt "$attempt_id" "$scratch/policy.json") == "$attempt_id" ]]
[[ $(db -c "SELECT encode(digest((a.result::text||s.evidence::text),'sha256'),'hex')||'|'||s.accepted_at::text FROM simulation.attempt a JOIN simulation.submission s ON s.attempt_id=a.id WHERE a.id='$attempt_id'") == "$final_snapshot" ]]
[[ $(db -c "SELECT count(*) FROM simulation.submission WHERE attempt_id='$attempt_id'") == 1 ]]
[[ $(db -c "SELECT count(*) FROM simulation.supervised_kubernetes_policy WHERE attempt_id='$attempt_id'") == 1 ]]
if cluster_exists "$managed_cluster" || docker_call inspect "$node_name" >/dev/null 2>&1; then
    echo 'Pure replay grading created or retained a Kind runtime.' >&2
    exit 1
fi

echo 'Supervised Kubernetes capture, restart, and replay-grade durability passed.'
