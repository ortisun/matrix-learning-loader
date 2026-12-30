#!/usr/bin/env bash
# Run the platform locally with persistent data.
#
#   infrastructure/dev/up.sh          build, migrate, refresh content, start everything
#   infrastructure/dev/up.sh --resume reuse previously loaded program packages
#   infrastructure/dev/up.sh --reset  delete the local database first
#
# Open http://localhost:3330/dev/login and choose a persona. Ctrl+C stops the
# processes; the database container and its volume keep the data.
set -euo pipefail
cd "$(dirname "$0")/../.."

if (( $# > 1 )) || [[ -n ${1:-} && $1 != --reset && $1 != --resume ]]; then
    echo "Usage: infrastructure/dev/up.sh [--resume|--reset]" >&2
    exit 2
fi
source infrastructure/dev/instance.sh
configure_instance
mkdir -p "$logs"
chmod 700 "$state"

for tool in docker cargo node jq openssl lsof; do
    command -v "$tool" >/dev/null || { echo "Missing $tool" >&2; exit 1; }
done
for port in "$public_port" "$app_port" "$gateway_port" "$excalidraw_port" "$drawio_port" "$bpmn_port"; do
    if lsof -nP -iTCP:"$port" -sTCP:LISTEN >/dev/null 2>&1; then
        echo "Port $port is already in use. Choose another MATRIX_DEV_INSTANCE_PORT or stop the other process." >&2
        exit 1
    fi
done
if [[ -n ${MATRIX_DEV_INSTANCE_PORT:-} ]]; then
    # Docker names are shared across worktrees. Check ownership before reset.
    owner=$(cd "$state" && pwd -P)
    if docker volume inspect "$volume" >/dev/null 2>&1 &&
       [[ $(docker volume inspect -f '{{index .Labels "matrix.dev.state"}}' "$volume") != "$owner" ]]; then
        echo "Instance $public_port belongs to another directory. Choose another port." >&2
        exit 1
    fi
    if ! docker container inspect "$container" >/dev/null 2>&1 &&
       lsof -nP -iTCP:"$db_port" -sTCP:LISTEN >/dev/null 2>&1; then
        echo "Database port $db_port is already in use." >&2
        exit 1
    fi
fi
if [[ ${1:-} == --reset ]]; then
    docker rm -fv "$container" >/dev/null 2>&1 || true
    docker volume rm "$volume" >/dev/null 2>&1 || true
    rm -f "$state/password" "$state/host-id"
    echo "Local database removed."
fi

if [[ -n ${MATRIX_DEV_INSTANCE_PORT:-} ]]; then
    docker volume create --label "matrix.dev.state=$owner" "$volume" >/dev/null
fi
bindgen=$(command -v wasm-bindgen || echo "$HOME/.cargo/bin/wasm-bindgen")
[[ -x $bindgen && $("$bindgen" --version) == "wasm-bindgen 0.2.130" ]] || {
    echo "Install wasm-bindgen-cli 0.2.130: cargo install wasm-bindgen-cli --version 0.2.130 --locked" >&2
    exit 1
}
docker image inspect matrix-learning-postgres:17.12 >/dev/null 2>&1 || infrastructure/postgres/build.sh

[[ -s $state/password ]] || openssl rand -hex 24 > "$state/password"
[[ -s $state/host-id ]] || uuidgen | tr '[:upper:]' '[:lower:]' > "$state/host-id"
password=$(cat "$state/password")
app_url="postgres://matrix_dev_app:$password@127.0.0.1:$db_port/postgres"
reviewer_url="postgres://matrix_dev_reviewer:$password@127.0.0.1:$db_port/postgres"

echo "Building..."
cargo build --locked -p learning-server -p catalog-check -p examination-worker -p lab-worker \
    -p terminal-broker -p terminal-gateway -p generation-worker 2>&1 | tail -1
cargo build --locked --release -p learning-web --target wasm32-unknown-unknown --features hydrate 2>&1 | tail -1
"$bindgen" --target web --remove-name-section --out-dir target/site/pkg \
    target/wasm32-unknown-unknown/release/learning_web.wasm

if ! docker container inspect "$container" >/dev/null 2>&1; then
    docker run -d --name "$container" -p "127.0.0.1:$db_port:5432" -v "$volume:/var/lib/postgresql/data" \
        -e POSTGRES_PASSWORD="$password" matrix-learning-postgres:17.12 >/dev/null
fi
docker start "$container" >/dev/null
db() { docker exec -i "$container" psql -XqAt -v ON_ERROR_STOP=1 -U postgres "$@"; }
for ((attempt=0; attempt<60; attempt++)); do
    [[ $(db -c "SELECT current_setting('listen_addresses')<>''" 2>/dev/null) == t ]] && break
    sleep 1
done

# Apply only new migrations and refuse edited ones.
db -c "CREATE SCHEMA IF NOT EXISTS dev;
       CREATE TABLE IF NOT EXISTS dev.applied_migration(
           name text PRIMARY KEY, sha256 text NOT NULL, applied_at timestamptz NOT NULL DEFAULT now());
       CREATE TABLE IF NOT EXISTS dev.seed(name text PRIMARY KEY, done_at timestamptz NOT NULL DEFAULT now());"
# The launcher is the only migration writer for this local instance.
history=$(db -c "SELECT name,sha256 FROM dev.applied_migration")
applied=0
for migration in migrations/*.sql; do
    name=$(basename "$migration")
    digest=$(shasum -a 256 "$migration" | cut -d' ' -f1)
    recorded=$(awk -F'|' -v name="$name" '$1 == name {print $2}' <<< "$history")
    if [[ -z $recorded ]]; then
        db < "$migration" >/dev/null
        db -v name="$name" -v digest="$digest" <<'SQL'
INSERT INTO dev.applied_migration(name,sha256) VALUES(:'name',:'digest');
SQL
        applied=$((applied+1))
    elif [[ $recorded != "$digest" ]]; then
        echo "Migration $name changed after it was applied. Run with --reset." >&2
        exit 1
    fi
done
echo "Migrations applied: $applied new."
db -v pw="$password" -f - < infrastructure/dev/roles.sql >/dev/null
db -f - < infrastructure/dev/dev-login.sql >/dev/null

seeded() { [[ $(db -v name="$1" <<<"SELECT count(*) FROM dev.seed WHERE name=:'name';") == 1 ]]; }
mark() { db -v name="$1" <<<"INSERT INTO dev.seed(name) VALUES(:'name') ON CONFLICT DO NOTHING;"; }
catalog() { DATABASE_URL="$app_url" target/debug/catalog-check "$@" >/dev/null; }
review() { DATABASE_URL="$reviewer_url" target/debug/catalog-check "$@" >/dev/null; }
rationale='Local development seed - not editorially reviewed'

approve_lessons() {
    local editions
    editions=$(db -v program="$1" <<'SQL'
SELECT l.edition_id FROM content.lesson l
WHERE l.program_id=:'program' AND NOT EXISTS (
  SELECT FROM content.approval a
  WHERE (a.program_id,a.curriculum_version,a.lesson_id,a.locale,a.revision)
      =(l.program_id,l.curriculum_version,l.lesson_id,l.locale,l.revision))
ORDER BY l.lesson_id,l.locale,l.revision;
SQL
)
    if [[ -n $editions ]]; then review --approve-lessons "$rationale" <<< "$editions"; fi
}

seed_blueprints() {
    local package=$1 blueprint
    for blueprint in "$package"/blueprints/*.json; do
        [[ -e $blueprint ]] || continue
        catalog --blueprint "$blueprint"
        db -v blueprint="$(jq -er '.id' "$blueprint")" <<'SQL'
UPDATE examination.blueprint SET available=true WHERE id=:'blueprint'::uuid AND NOT available;
SQL
    done
}

# Import a program package as drafts, then approve it with the separate
# reviewer login and list the program. Seeds are marked as unreviewed.
seed_program() {
    local package=$1 name=$2 program
    program=$(jq -er '.program' "$package/coverage.json")
    seeded "program:$program" && return
    echo "Seeding $program..."
    db -v program="$program" -v name="$name" <<'SQL'
INSERT INTO catalog.program(program_id,name) VALUES(:'program',:'name') ON CONFLICT DO NOTHING;
SQL
    catalog --import "$package/coverage.json"
    if [[ -d $package/lessons ]]; then catalog --lesson-dir "$package/lessons"; fi
    if [[ -d $package/questions ]]; then catalog --practice-dir "$package/questions"; fi
    approve_lessons "$program"
    if [[ -d $package/questions ]]; then review --approve-practice-dir "$package/questions" "$rationale"; fi
    if [[ -f $package/lesson-questions.json ]]; then catalog --lesson-questions "$package"; fi
    if [[ -f $package/lesson-order.json ]]; then catalog --lesson-order "$package"; fi
    if [[ -f $package/retired-lessons.json ]]; then catalog --retired-lessons "$package"; fi
    if [[ -d $package/flashcards ]]; then
        for deck in "$package"/flashcards/*.json; do
            [[ -e $deck ]] || continue
            catalog --deck "$deck"
            review --approve-deck "$deck" "$rationale"
        done
    fi
    seed_blueprints "$package"
    db -v program="$program" <<'SQL'
UPDATE catalog.program SET listed=true WHERE program_id=:'program';
SQL
    mark "program:$program"
}
# Only skip refresh on explicit request. Missing programs still seed below.
if [[ ${1:-} == --resume ]]; then
    echo "Reusing existing program content. Run without --resume to import new revisions."
else
    for package in content/programs/*/*; do
        [[ -f $package/coverage.json ]] || continue
        program=$(jq -er '.program' "$package/coverage.json")
        seeded "program:$program" || continue
        if [[ -d $package/lessons ]]; then catalog --lesson-dir "$package/lessons"; fi
        approve_lessons "$program"
        if [[ -d $package/questions ]]; then
            catalog --practice-dir "$package/questions"
            review --approve-practice-dir "$package/questions" "$rationale"
        fi
        if [[ -f $package/lesson-questions.json ]]; then catalog --lesson-questions "$package"; fi
        if [[ -f $package/lesson-order.json ]]; then catalog --lesson-order "$package"; fi
        if [[ -f $package/retired-lessons.json ]]; then catalog --retired-lessons "$package"; fi
        seed_blueprints "$package"
        for deck in "$package"/flashcards/*.json; do
            [[ -e $deck ]] || continue
            catalog --deck "$deck"
            review --approve-deck "$deck" "$rationale"
        done
    done
fi
# Seed new programs after refreshing existing ones so a first start imports each package once.
seed_program content/programs/cncf/cks 'Certified Kubernetes Security Specialist (CKS)'
seed_program content/programs/cncf/cka 'Certified Kubernetes Administrator (CKA)'
seed_program content/programs/cncf/ckad 'Certified Kubernetes Application Developer (CKAD)'
seed_program content/programs/apimec/cnpi-cb 'CNPI CB: Conteúdo Brasileiro'
seed_program content/programs/apimec/cnpi-cg1 'CNPI CG1: Conteúdo Global 1'
seed_program content/programs/apimec/cnpi-ct1 'CNPI CT1: Conteúdo Técnico 1'
seed_program content/programs/apimec/cnpi-cr 'CNPI CR: Reciclagem Fundamentalista'
seed_program content/programs/apimec/cnpi-cr-t 'CNPI CR-T: Reciclagem Técnica'
seed_program content/programs/apimec/cnpi-cr-p 'CNPI CR-P: Reciclagem Plena'
seed_program content/programs/cncf/kcna 'Kubernetes and Cloud Native Associate (KCNA)'
seed_program content/programs/cncf/kcsa 'Kubernetes and Cloud Native Security Associate (KCSA)'
seed_program content/programs/cncf/pca 'Prometheus Certified Associate (PCA)'
seed_program content/programs/cncf/otca 'OpenTelemetry Certified Associate (OTCA)'
seed_program content/programs/cncf/cca 'Cilium Certified Associate (CCA)'
seed_program content/programs/cncf/ica 'Istio Certified Associate (ICA)'
seed_program content/programs/cncf/kca 'Kyverno Certified Associate (KCA)'
seed_program content/programs/cncf/capa 'Certified Argo Project Associate (CAPA)'
seed_program content/programs/cncf/cgoa 'GitOps Certified Associate (CGOA)'
seed_program content/programs/cncf/cba 'Certified Backstage Associate (CBA)'
seed_program content/programs/cncf/cnpa 'Certified Cloud Native Platform Engineering Associate (CNPA)'
seed_program content/programs/cncf/cnpe 'Certified Cloud Native Platform Engineer (CNPE)'
seed_program content/programs/linux-foundation/lfcs 'Linux Foundation Certified System Administrator (LFCS)'
seed_program content/programs/matrix/system-programming 'System Programming · C, POSIX, TCP/IP e TLS'
seed_program content/programs/matrix/english-for-tech 'Inglês para o trabalho em tecnologia'
seed_program content/programs/matrix/portuguese-at-work 'Português no trabalho'
seed_program content/programs/matrix/public-speaking 'Oratória e dicção'
seed_program content/programs/cncf/ckne 'Certified Kubernetes Network Engineer (CKNE)'
seed_program content/programs/aws/cloud-practitioner 'AWS Certified Cloud Practitioner'
seed_program content/programs/aws/security-specialty 'AWS Certified Security – Specialty'
seed_program content/programs/aws/data-engineer-associate 'AWS Certified Data Engineer – Associate'
seed_program content/programs/aws/machine-learning-engineer-associate 'AWS Certified Machine Learning Engineer – Associate (MLA-C02)'
seed_program content/programs/concursos/analista-ti 'Analista de TI (modelo Cebraspe)'
# Essay prompts (ADR 0025), also for a database seeded before they existed.
if ! seeded essays:v2; then
    for essay in content/programs/*/*/essays/*.json; do
        [[ -e $essay ]] || continue
        catalog --essay "$essay"
        review --approve-essay "$essay" "$rationale"
    done
    mark essays:v2
fi
# Prerequisite graphs, so the knowledge map draws its edges: the catalog
# manager persona drafts each revision and the reviewer persona approves it
# with the seed rationale, like every other seeded artifact.
prerequisite_cli() {
    local persona=$1 token
    shift
    token=$(db -v persona="$persona" <<<"SELECT dev.issue_session(:'persona');")
    DATABASE_URL="$app_url" MATRIX_SESSION_TOKEN="$token" target/debug/catalog-check "$@"
}
for graph in content/programs/*/*/prerequisites/*.json; do
    [[ -e $graph ]] || continue
    seeded "prerequisites:$graph" && continue
    package=${graph%/prerequisites/*}
    program=$(jq -er '.program' "$package/coverage.json")
    public=$(db -v program="$program" <<<"SELECT public_id FROM catalog.program WHERE program_id=:'program';")
    [[ -n $public ]] || continue
    version=$(jq -er '.curriculum_version' "$graph")
    revision=$(jq -er '.revision' "$graph")
    prerequisite_cli gestor --prerequisite-draft "$public" "$graph" >/dev/null
    digest=$(prerequisite_cli revisor --review-prerequisites "$public" "$version" "$revision" | jq -er '.digest')
    prerequisite_cli revisor --approve-prerequisites "$public" "$version" "$revision" "$digest" "$rationale" >/dev/null
    mark "prerequisites:$graph"
done

# Container laboratories with terminal access, plus a timed practical exam.
if ! seeded labs:cks; then
    echo "Seeding laboratories..."
    for lab in content/programs/cncf/cks/labs/binary-integrity.json \
               content/programs/cncf/cks/labs/staging-integrity-troubleshooting.json; do
        db -v spec="$(jq -c . "$lab")" <<'SQL'
INSERT INTO simulation.scenario(program_id,curriculum_version,objective_id,specification,ttl_seconds,approved)
SELECT 'cks','1.37',(:'spec'::jsonb)->>'objective',:'spec'::jsonb,1800,true;
INSERT INTO simulation.terminal_profile(scenario_fingerprint)
SELECT digest((:'spec'::jsonb)::text,'sha256') ON CONFLICT DO NOTHING;
SQL
    done
    db <<'SQL'
INSERT INTO examination.practical_blueprint(edition_id,scenario_id,title,duration_seconds,available)
SELECT edition.edition_id,scenario.id,'Prova prática: integridade de binários',1200,true
FROM content.approved_edition AS edition
JOIN simulation.scenario AS scenario USING(program_id,curriculum_version,objective_id)
WHERE edition.program_id='cks' AND edition.objective_id='setup-5' AND edition.locale='pt-BR'
  AND scenario.specification->>'id'='binary-integrity'
ORDER BY edition.revision DESC LIMIT 1;
SQL
    mark labs:cks
fi

# Linux command practice and timed exams use the same approved tasks.
if ! seeded labs:lfcs:v2; then
    for lab in content/programs/linux-foundation/lfcs/labs/*.json; do
        db -v spec="$(jq -c . "$lab")" <<'SQL'
BEGIN;
-- An earlier version of the same task leaves the lessons and the exams.
UPDATE examination.practical_blueprint AS exam SET available=false
FROM simulation.scenario AS old
WHERE exam.scenario_id=old.id AND exam.available AND old.program_id='lfcs'
  AND old.specification->>'id'=(:'spec'::jsonb)->>'id'
  AND (old.specification->>'version')::integer < ((:'spec'::jsonb)->>'version')::integer;
UPDATE simulation.scenario AS old SET approved=false
WHERE old.approved AND old.program_id='lfcs'
  AND old.specification->>'id'=(:'spec'::jsonb)->>'id'
  AND (old.specification->>'version')::integer < ((:'spec'::jsonb)->>'version')::integer;
INSERT INTO simulation.scenario(program_id,curriculum_version,objective_id,specification,ttl_seconds,approved)
SELECT 'lfcs','lfcs-2026-12-06',(:'spec'::jsonb)->>'objective',:'spec'::jsonb,1800,true
WHERE NOT EXISTS (SELECT FROM simulation.scenario WHERE program_id='lfcs' AND specification=:'spec'::jsonb);
INSERT INTO simulation.terminal_profile(scenario_fingerprint)
SELECT digest((:'spec'::jsonb)::text,'sha256') ON CONFLICT DO NOTHING;
INSERT INTO examination.practical_blueprint(edition_id,scenario_id,title,duration_seconds,available)
SELECT DISTINCT ON (edition.locale) edition.edition_id, scenario.id,
       'LFCS · '||(scenario.specification->>'title'),1200,true
FROM content.approved_edition AS edition
JOIN simulation.scenario AS scenario USING(program_id,curriculum_version,objective_id)
WHERE edition.program_id='lfcs' AND scenario.specification=:'spec'::jsonb
  AND NOT EXISTS (SELECT FROM examination.practical_blueprint b JOIN content.lesson l USING(edition_id)
                  WHERE b.scenario_id=scenario.id AND l.locale=edition.locale)
ORDER BY edition.locale,(edition.lesson_id='files-text-and-permissions') DESC,edition.revision DESC,edition.edition_id;
COMMIT;
SQL
    done
    mark labs:lfcs:v2
fi

# Kubernetes task laboratories on kind (ADR 0018). Each published task file is
# a reviewed scenario; here they are seeded as approved local fixtures.
# Every kind task of CKA, CKAD and CKS, so each lesson can open the lab of
# its own topic; a task already seeded is skipped.
if ! seeded labs:kubernetes-tasks:v3; then
    for lab in content/programs/cncf/{cka,ckad,cks}/labs/*.json; do
        [[ -f $lab ]] || continue
        jq -e '.format == "kubernetes-task/v1"' "$lab" >/dev/null || continue
        db -v spec="$(jq -c . "$lab")" -v curriculum="$(jq -er '.version' "${lab%/labs/*}/coverage.json")" <<'SQL'
-- Replace only earlier local fixtures. Editorial revisions and attempts
-- retain their identity, specification and approval history.
BEGIN;
UPDATE simulation.scenario AS old SET approved=false
WHERE old.approved AND old.program_id=(:'spec'::jsonb)->>'program'
    AND old.curriculum_version=:'curriculum'
    AND old.specification->>'format'='kubernetes-task/v1'
    AND old.specification->>'id'=(:'spec'::jsonb)->>'id'
    AND (old.specification->>'version')::integer < ((:'spec'::jsonb)->>'version')::integer
    AND NOT EXISTS (SELECT FROM simulation.browser_scenario_author_event AS author
                    WHERE author.scenario_id=old.id);
INSERT INTO simulation.scenario(program_id,curriculum_version,objective_id,specification,ttl_seconds,approved)
SELECT (:'spec'::jsonb)->>'program',:'curriculum',(:'spec'::jsonb)->>'objective',:'spec'::jsonb,
       ((:'spec'::jsonb)->>'ttl_seconds')::integer,true
WHERE NOT EXISTS(SELECT FROM simulation.scenario AS seeded
    WHERE seeded.program_id=(:'spec'::jsonb)->>'program'
      AND seeded.curriculum_version=:'curriculum'
      AND seeded.specification->>'id'=(:'spec'::jsonb)->>'id'
      AND (seeded.specification->>'version')::integer >= ((:'spec'::jsonb)->>'version')::integer);
COMMIT;
SQL
    done
    mark labs:kubernetes-tasks:v3
fi

# Which lesson each laboratory practises, once the laboratories exist.
for package in content/programs/*/*; do
    if [[ -f $package/lesson-labs.json ]]; then catalog --lesson-labs "$package"; fi
done

# Optional: laboratory drafts through OpenAI (ADR 0012) when a key is present.
openai_snapshot=${LABORATORY_OPENAI_SNAPSHOT:-gpt-5.5-2026-04-23}
if [[ -n ${MATRIX_AI_API_KEY:-} ]] && ! seeded openai:laboratory; then
    db -v model="$openai_snapshot" <<'SQL'
INSERT INTO retrieval.generation_model_approval(approval_id,provider_model,provider_digest,
    prompt_policy,prompt_sha256,dataset_sha256,capture_sha256,report_sha256,reviewer)
VALUES (gen_random_uuid(),:'model',encode(digest('openai-model:'||:'model','sha256'),'hex'),
    'laboratory-draft/1',repeat('0',64),repeat('0',64),repeat('0',64),repeat('0',64),
    'Local development - not evaluated');
INSERT INTO simulation.scenario_generation_model(model_id,provider,provider_model,provider_digest,approval_id,enabled)
SELECT 'laboratory-drafter','openai',:'model',encode(digest('openai-model:'||:'model','sha256'),'hex'),
    approval.approval_id,true
FROM retrieval.generation_model_approval AS approval
WHERE approval.provider_model=:'model' AND approval.prompt_policy='laboratory-draft/1'
ORDER BY approval.approved_at DESC LIMIT 1;
SQL
    mark openai:laboratory
fi

# Optional: essay grading through OpenAI (ADR 0025) when a key is present.
essay_snapshot=${ESSAY_OPENAI_SNAPSHOT:-$openai_snapshot}
if [[ -n ${MATRIX_AI_API_KEY:-} ]] && ! seeded openai:essays; then
    db -v model="$essay_snapshot" <<'SQL'
INSERT INTO retrieval.generation_model_approval(approval_id,provider_model,provider_digest,
    prompt_policy,prompt_sha256,dataset_sha256,capture_sha256,report_sha256,reviewer)
VALUES (gen_random_uuid(),:'model',encode(digest('openai-model:'||:'model','sha256'),'hex'),
    'essay-grading/1',repeat('0',64),repeat('0',64),repeat('0',64),repeat('0',64),
    'Local development - not evaluated');
INSERT INTO assessment.essay_grading_model(model_id,provider,provider_model,provider_digest,approval_id,enabled)
SELECT 'essay-grader','openai',:'model',encode(digest('openai-model:'||:'model','sha256'),'hex'),
    approval.approval_id,true
FROM retrieval.generation_model_approval AS approval
WHERE approval.provider_model=:'model' AND approval.prompt_policy='essay-grading/1'
ORDER BY approval.approved_at DESC LIMIT 1;
SQL
    mark openai:essays
fi

# Optional: the conversation partner through OpenAI (ADR 0027).
conversation_snapshot=${CONVERSATION_OPENAI_SNAPSHOT:-$openai_snapshot}
if [[ -n ${MATRIX_AI_API_KEY:-} ]] && ! seeded openai:conversation; then
    db -v model="$conversation_snapshot" <<'SQL'
INSERT INTO retrieval.generation_model_approval(approval_id,provider_model,provider_digest,
    prompt_policy,prompt_sha256,dataset_sha256,capture_sha256,report_sha256,reviewer)
VALUES (gen_random_uuid(),:'model',encode(digest('openai-model:'||:'model','sha256'),'hex'),
    'conversation-partner/1',repeat('0',64),repeat('0',64),repeat('0',64),repeat('0',64),
    'Local development - not evaluated');
INSERT INTO workspace.conversation_model(model_id,provider,provider_model,provider_digest,approval_id,enabled)
SELECT 'conversation-partner','openai',:'model',encode(digest('openai-model:'||:'model','sha256'),'hex'),
    approval.approval_id,true
FROM retrieval.generation_model_approval AS approval
WHERE approval.provider_model=:'model' AND approval.prompt_policy='conversation-partner/1'
ORDER BY approval.approved_at DESC LIMIT 1;
SQL
    mark openai:conversation
fi

# Optional: "explain another way" through OpenAI (ADR 0033).
explainer_snapshot=${EXPLAINER_OPENAI_SNAPSHOT:-$openai_snapshot}
if [[ -n ${MATRIX_AI_API_KEY:-} ]] && ! seeded openai:explainer; then
    db -v model="$explainer_snapshot" <<'SQL'
INSERT INTO retrieval.generation_model_approval(approval_id,provider_model,provider_digest,
    prompt_policy,prompt_sha256,dataset_sha256,capture_sha256,report_sha256,reviewer)
VALUES (gen_random_uuid(),:'model',encode(digest('openai-model:'||:'model','sha256'),'hex'),
    'topic-explainer/1',repeat('0',64),repeat('0',64),repeat('0',64),repeat('0',64),
    'Local development - not evaluated');
INSERT INTO workspace.explainer_model(model_id,provider,provider_model,provider_digest,approval_id,enabled)
SELECT 'topic-explainer','openai',:'model',encode(digest('openai-model:'||:'model','sha256'),'hex'),
    approval.approval_id,true
FROM retrieval.generation_model_approval AS approval
WHERE approval.provider_model=:'model' AND approval.prompt_policy='topic-explainer/1'
ORDER BY approval.approved_at DESC LIMIT 1;
SQL
    mark openai:explainer
fi

# Drawing editors (ADR 0028) on their own origin: 127.0.0.1 while the platform
# is opened on localhost, so the server accepts them as a separate host.
docker rm -f "${editors[@]}" >/dev/null 2>&1 || true
if ! docker image inspect matrix-learning-excalidraw:0.18.1 >/dev/null 2>&1; then
    echo "Building the Excalidraw editor..."
    (cd integrations/excalidraw && npm ci --silent && npm run --silent build) >/dev/null
    docker build -q -t matrix-learning-excalidraw:0.18.1 integrations/excalidraw >/dev/null
fi
docker run -d --name "${editors[0]}" -e PLATFORM_ORIGIN="http://localhost:$public_port" \
    -p "127.0.0.1:$excalidraw_port:8080" matrix-learning-excalidraw:0.18.1 >/dev/null
docker run -d --name "${editors[1]}" -p "127.0.0.1:$drawio_port:8080" \
    jgraph/drawio@sha256:9911eb718f41ad68bd5f348f1c8ae4c54e032580d12b1c0a6bb65982f4e04576 >/dev/null
if ! docker image inspect matrix-learning-bpmn:18.33.1 >/dev/null 2>&1; then
    echo "Building the BPMN editor..."
    (cd integrations/bpmn && npm ci --silent && npm run --silent build) >/dev/null
    docker build -q -t matrix-learning-bpmn:18.33.1 integrations/bpmn >/dev/null
fi
docker run -d --name "${editors[2]}" -e PLATFORM_ORIGIN="http://localhost:$public_port" \
    -p "127.0.0.1:$bpmn_port:8080" matrix-learning-bpmn:18.33.1 >/dev/null

pids=()
stop() {
    trap - INT TERM EXIT
    for pid in "${pids[@]}"; do kill "$pid" 2>/dev/null || true; done
    docker rm -f "${editors[@]}" >/dev/null 2>&1 || true
    wait 2>/dev/null || true
    if [[ -n ${broker_dir:-} ]]; then rmdir "$broker_dir" 2>/dev/null || true; fi
    echo "Stopped. Data is kept in the $volume volume."
}
trap stop INT TERM EXIT
start() {
    local name=$1
    shift
    "$@" > "$logs/$name.log" 2>&1 &
    pids+=("$!")
}

# Keep the Unix socket short and private even in deeply nested worktrees.
broker_dir=$(mktemp -d /tmp/matrix-broker.XXXXXXXX)
broker_socket="$(cd "$broker_dir" && pwd -P)/broker.sock"
host_id=$(cat "$state/host-id")
origin="http://localhost:$public_port"

terminal_env=(LAB_TERMINAL_ORIGIN="$origin" LAB_TERMINAL_ALLOW_LOOPBACK_HTTP=true)
start broker env "${terminal_env[@]}" LAB_HOST_ID="$host_id" LAB_TERMINAL_BROKER_SOCKET="$broker_socket" LAB_TERMINAL_GATEWAY_UID="$(id -u)" \
    LAB_TERMINAL_BROKER_DATABASE_URL="$app_url" target/debug/terminal-broker
for ((attempt=0; attempt<50; attempt++)); do [[ -S $broker_socket ]] && break; sleep .2; done
[[ -S $broker_socket ]] || { echo "Terminal broker failed to start. Check $logs/broker.log" >&2; exit 1; }
start gateway env -u DATABASE_URL -u LAB_TERMINAL_BROKER_DATABASE_URL -u DOCKER_HOST "${terminal_env[@]}" LAB_TERMINAL_BROKER_SOCKET="$broker_socket" \
    LAB_TERMINAL_BROKER_UID="$(id -u)" LAB_TERMINAL_GATEWAY_ADDR="127.0.0.1:$gateway_port" \
    target/debug/terminal-gateway
server_env=(DATABASE_URL="$app_url" EXAM_GRADING_DATABASE_URL="$app_url" LISTEN_ADDR="127.0.0.1:$app_port"
    MATRIX_DEV_LOGIN=1 LAB_TERMINAL_TICKETS_ENABLED=true LAB_TERMINAL_BROWSER_ENABLED=true
    "${terminal_env[@]}" LAB_KUBERNETES_BROWSER_ENABLED=false
    EXCALIDRAW_ORIGIN="http://127.0.0.1:$excalidraw_port" DRAWIO_ORIGIN="http://127.0.0.1:$drawio_port"
    BPMN_ORIGIN="http://127.0.0.1:$bpmn_port")
if [[ -n ${MATRIX_AI_API_KEY:-} ]]; then
    server_env+=(LABORATORY_GENERATION_MODEL=laboratory-drafter ESSAY_GRADING_MODEL=essay-grader
        SPEECH_TRANSCRIPTION_ENABLED=true CONVERSATION_MODEL=conversation-partner EXPLAINER_MODEL=topic-explainer)
fi
start server env "${server_env[@]}" target/debug/learning-server
start lab-worker env DATABASE_URL="$app_url" LAB_TERMINAL_REGISTRATION_ENABLED=true LAB_HOST_ID="$host_id" \
    target/debug/lab-worker
start qualification env DATABASE_URL="$app_url" target/debug/lab-worker --qualification-loop
if command -v kind >/dev/null; then
    docker image inspect matrix-kubectl:1.37.0 >/dev/null 2>&1 ||
        docker build -q -t matrix-kubectl:1.37.0 infrastructure/labs/kubectl >/dev/null
    # One local learner: cluster-admin tasks are allowed and two clusters at most.
    start kubernetes-tasks env DATABASE_URL="$app_url" LAB_HOST_ID="$host_id" \
        MATRIX_KIND_TRUSTED_LEARNERS=1 MATRIX_KIND_CLUSTER_LIMIT=2 \
        target/debug/lab-worker --kubernetes-tasks-loop
fi
start exam-worker env DATABASE_URL="$app_url" target/debug/examination-worker
if [[ -n ${MATRIX_AI_API_KEY:-} ]]; then
    start laboratory-drafts env DATABASE_URL="$app_url" target/debug/laboratory-draft-worker
    start essay-grading env DATABASE_URL="$app_url" target/debug/essay-grading-worker
    start speech-transcription env DATABASE_URL="$app_url" target/debug/speech-transcription-worker
    start conversation-partner env DATABASE_URL="$app_url" target/debug/conversation-partner-worker
    start topic-explainer env DATABASE_URL="$app_url" target/debug/topic-explainer-worker
fi
start proxy node infrastructure/dev/proxy.mjs "$public_port" "$app_port" "$gateway_port"

ready=false
for ((attempt=0; attempt<100; attempt++)); do
    if curl -fsS -o /dev/null "$origin/dev/login" 2>/dev/null; then ready=true; break; fi
    sleep .3
done
if [[ $ready != true ]]; then
    echo "The application did not start. See $logs/." >&2
    tail -5 "$logs"/proxy.log "$logs"/server.log >&2
    exit 1
fi
cat <<EOF

Matrix Learning is running locally.
  Sign in:  $origin/dev/login
  Catalog:  $origin/pt-BR
  Logs:     $logs/
  Database: postgres://postgres@127.0.0.1:$db_port (password in $state/password)
Press Ctrl+C to stop.
EOF
wait
