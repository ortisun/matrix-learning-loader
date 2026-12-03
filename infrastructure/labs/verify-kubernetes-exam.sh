#!/usr/bin/env bash
# A kubernetes-exam/v1 mock exam end to end (ADR 0019): package import with
# composition, qualification on its clusters, independent review, a practical
# exam blueprint, then a learner attempt on one cluster per context, solved
# through one kubectl terminal, submitted, graded by weight and removed.
set -euo pipefail
cd "$(dirname "$0")/../.."

postgres_image=${1:-matrix-learning-postgres:17.12}
tmp=$(mktemp -d)
name="matrix-exam-package-$(uuidgen | tr '[:upper:]' '[:lower:]')"
password=$(openssl rand -hex 24)
manager_token=$(openssl rand -hex 32)
reviewer_token=$(openssl rand -hex 32)
learner_token=$(openssl rand -hex 32)

attempt_id=$(uuidgen | tr '[:upper:]' '[:lower:]')
cleanup() {
    for context in k8s-c1 k8s-c2; do
        kind delete cluster --name "matrix-kx-$(tr -d - <<<"$attempt_id" | cut -c1-12)-$context" >/dev/null 2>&1 || true
    done
    docker network rm "matrix-kt-$(tr -d - <<<"$attempt_id")" >/dev/null 2>&1 || true
    docker container rm --force --volumes "matrix-kterm-$attempt_id" >/dev/null 2>&1 || true
    docker container rm --force --volumes "$name" >/dev/null 2>&1 || true
    rm -rf "$tmp"
}
trap cleanup EXIT

command -v jq >/dev/null
command -v kind >/dev/null
docker image inspect matrix-kubectl:1.37.0 >/dev/null 2>&1 ||
    docker build -q -t matrix-kubectl:1.37.0 infrastructure/labs/kubectl >/dev/null
cargo build --locked --offline -p catalog-check -p lab-worker -p kind-rbac-lab

docker run -d --name "$name" -p 127.0.0.1::5432 \
    -e POSTGRES_PASSWORD="$password" "$postgres_image" >/dev/null
db() { docker exec -i "$name" psql -XqAt -v ON_ERROR_STOP=1 -U postgres "$@"; }
login_db() {
    local role=$1
    shift
    docker exec -e PGPASSWORD="$password" -i "$name" \
        psql -h 127.0.0.1 -XqAt -v ON_ERROR_STOP=1 -U "$role" -d postgres "$@"
}
for ((attempt=0; attempt<40; attempt++)); do
    if [[ $(db -c "SELECT count(*) FROM pg_extension WHERE extname='pgcrypto' AND current_setting('listen_addresses')<>''" 2>/dev/null) == 1 ]]; then
        break
    fi
    sleep 1
done
for migration in migrations/*.sql; do db < "$migration"; done
db -v pw="$password" -v manager_token="$manager_token" \
    -v reviewer_token="$reviewer_token" -v learner_token="$learner_token" \
    < tests/sql/scenario-package-setup.sql

dbport=$(docker port "$name" 5432/tcp | cut -d: -f2)
program_uuid=$(db -c "SELECT public_id FROM catalog.program WHERE program_id='cks'")
importer_database="postgres://scenario_package_importer:$password@127.0.0.1:$dbport/postgres"
worker_database="postgres://scenario_package_worker:$password@127.0.0.1:$dbport/postgres"

# The fixture curriculum is CKS 1.37; offer the exam under its setup-5 lesson.
program=content/programs/cncf/cka
mkdir -p "$tmp/package/exams" "$tmp/package/labs"
cp "$program"/labs/cka-rollout-recovery.json "$program"/labs/cka-scale-and-expose.json "$tmp/package/labs/"
jq '.program="cks" | .objective="setup-5"' "$program/exams/cka-mock-a.json" > "$tmp/package/exams/exam.json"
ttl=$(jq .ttl_seconds "$tmp/package/exams/exam.json")
jq -n --argjson ttl "$ttl" \
    '{format_version:1,curriculum_version:"1.37",scenarios:[{file:"exams/exam.json",ttl_seconds:$ttl}]}' \
    > "$tmp/package/manifest.json"
DATABASE_URL="$importer_database" MATRIX_SESSION_TOKEN="$manager_token" \
    target/debug/catalog-check --scenario-package "$program_uuid" "$tmp/package/manifest.json"
scenario_id=$(db -c "SELECT id FROM simulation.scenario WHERE specification->>'format'='kubernetes-exam/v1'")
[[ -n $scenario_id ]]
[[ $(db -c "SELECT jsonb_array_length(specification->'tasks') FROM simulation.scenario WHERE id='$scenario_id'") == 2 ]]

unset WORKER_METRICS_DATABASE_URL WORKER_METRICS_INTERVAL_SECONDS
DATABASE_URL="$worker_database" target/debug/lab-worker --qualify-scenario "$scenario_id"
[[ $(db -c "SELECT contract||' '||jsonb_array_length(report->'tasks') FROM simulation.browser_scenario_qualification_event WHERE scenario_id='$scenario_id'") == 'kubernetes-exam/v1 2' ]]
approval=$(login_db scenario_package_reviewer \
    -v reviewer_token="$reviewer_token" -v scenario_id="$scenario_id" <<'SQL'
SELECT digest FROM simulation.reviewer_scenario(:'reviewer_token',:'scenario_id'::uuid) \gset
SELECT simulation.approve_browser_scenario(
 :'reviewer_token',:'scenario_id'::uuid,:'digest','Verified on its clusters.'
);
SQL
)
[[ $approval == created ]]
[[ $(db -c "SELECT count(*) FROM simulation.lesson_lab WHERE id='$scenario_id'") == 0 ]]
echo 'Kubernetes exam import, composite qualification and independent review passed.'

# A practical exam blueprint offers the exam.
blueprint_id=$(uuidgen | tr '[:upper:]' '[:lower:]')
fingerprint=$(db -c "SELECT encode(public.digest(specification::text,'sha256'),'hex') FROM simulation.scenario WHERE id='$scenario_id'")
[[ $(db -c "SELECT examination.author_create_practical_blueprint_with_profile('$manager_token','$program_uuid','$blueprint_id','1.37','en-US','8a000000-0000-4000-8000-000000000021','$scenario_id','$fingerprint','CKA mock exam A',$ttl,'timed-practice/1')") == created ]]
version=$(db -c "SELECT visibility_version FROM examination.practical_blueprint WHERE id='$blueprint_id'")
[[ $(db -c "SELECT examination.author_set_practical_blueprint_availability('$manager_token','$program_uuid','$blueprint_id',$version,gen_random_uuid(),true,'Mock exam fixture')") =~ ^(created|updated|available)$ ]]

started=$(db -c "SELECT status||' '||attempt_id FROM examination.start_practical_attempt('$learner_token','$blueprint_id')")
[[ $started == created\ * ]]
attempt_id=${started#created }
[[ $(db -c "SELECT execution_provider FROM simulation.attempt WHERE id='$attempt_id'") == kubernetes-exam ]]
worker() {
    DATABASE_URL="postgres://postgres:$password@127.0.0.1:$dbport/postgres" \
        LAB_HOST_ID=8a000000-0000-4000-8000-0000000000aa \
        target/debug/lab-worker --kubernetes-tasks-once
}
state() { db -c "SELECT state FROM simulation.attempt WHERE id='$attempt_id'"; }
worker
[[ $(state) == ready ]]
terminal="matrix-kterm-$attempt_id"
learner_kubectl() {
    docker exec -i --user 10001:10001 -w /work "$terminal" kubectl --request-timeout=20s "$@"
}
[[ $(learner_kubectl config get-contexts -o name | sort | tr '\n' ' ') == 'k8s-c1 k8s-c2 ' ]]
# The exam page reads the tasks without their checks, keeps a flag and notes
# per task and measures the time on each task.
[[ $(db -c "SELECT count(*) FILTER(WHERE checks IS NULL)||' '||string_agg(context,',' ORDER BY ordinal) FROM examination.read_practical_exam_tasks('$learner_token','$attempt_id')") == '2 k8s-c1,k8s-c2' ]]
[[ $(db -c "SELECT examination.view_practical_exam_task('$learner_token','$attempt_id',1)") == viewed ]]
[[ $(db -c "SELECT status||' '||revision FROM examination.save_practical_exam_task('$learner_token','$attempt_id',2,0,true,'check the service later')") == 'saved 1' ]]
[[ $(db -c "SELECT status FROM examination.save_practical_exam_task('$learner_token','$attempt_id',2,0,false,'stale form')") == conflict ]]
[[ $(db -c "SELECT examination.view_practical_exam_task('$learner_token','$attempt_id',2)") == viewed ]]
[[ $(db -c "SELECT flagged||' '||draft FROM examination.read_practical_exam_tasks('$learner_token','$attempt_id') WHERE ordinal=2") == 'true check the service later' ]]
# Each task is solved on its own context, as in the real exam.
for index in 0 1; do
    context=$(jq -r ".tasks[$index].context" "$tmp/package/exams/exam.json")
    file=$(jq -r ".tasks[$index].file" "$tmp/package/exams/exam.json")
    task="$tmp/package/exams/$file"
    steps=$(jq '.solution | length' "$task")
    for ((step=0; step<steps; step++)); do
        arguments=()
        while IFS= read -r argument; do arguments+=("$argument"); done \
            < <(jq -r ".solution[$step].kubectl[]" "$task")
        learner_kubectl --context "$context" "${arguments[@]}" >/dev/null
    done
done
[[ $(db -c "SELECT examination.submit_practical_attempt('$learner_token','$attempt_id')") =~ ^(submitted|capturing|accepted|ok)$ ]] || \
    [[ $(state) == capturing ]]
worker
[[ $(state) == assessing ]]
worker
[[ $(state) == completed ]]
[[ $(db -c "SELECT result->>'evaluator'||' '||(result->>'score')||'/'||(result->>'maximum') FROM simulation.attempt WHERE id='$attempt_id'") == 'kubernetes-exam/1 10000/10000' ]]
[[ $(db -c "SELECT count(*) FROM examination.read_practical_exam_tasks('$learner_token','$attempt_id') WHERE jsonb_array_length(checks)>0") == 2 ]]
[[ $(db -c "SELECT examination.view_practical_exam_task('$learner_token','$attempt_id',1)") == closed ]]
worker
[[ -n $(db -c "SELECT cleaned_at FROM simulation.attempt WHERE id='$attempt_id'") ]]
if kind get clusters 2>/dev/null | grep -q "matrix-kx-$(tr -d - <<<"$attempt_id" | cut -c1-12)"; then
    echo 'An exam cluster survived cleanup.' >&2
    exit 1
fi
echo 'Kubernetes exam attempt: two clusters, one terminal with both contexts, weighted grading and cleanup passed.'
