#!/usr/bin/env bash
# Verify migration 0076 against practical blueprints and an attempt from 0075.
set -euo pipefail
cd "$(dirname "$0")/../.."
name="matrix-studio-upgrade-$(uuidgen | tr '[:upper:]' '[:lower:]')"
trap 'docker container rm --force --volumes "$name" >/dev/null 2>&1 || true' EXIT
docker run -d --network none --name "$name" -e POSTGRES_PASSWORD="$(uuidgen)" matrix-learning-postgres:17.12 >/dev/null
db() { docker exec -i "$name" psql -XqAt -v ON_ERROR_STOP=1 -U postgres "$@"; }
for ((n=0; n<40; n++)); do
    if [[ $(db -c "SELECT count(*) FROM pg_extension WHERE extname='pgcrypto' AND current_setting('listen_addresses')<>''" 2>/dev/null) == 1 ]]; then break; fi
    sleep 1
done
for migration in migrations/*.sql; do
    [[ $migration < migrations/0076_practical_blueprint_studio.sql ]] || break
    db < "$migration"
done
db <<'SQL'
INSERT INTO identity.membership(tenant_id,user_id) VALUES
 ('75555555-5555-4555-8555-555555555555','76666666-6666-4666-8666-666666666666');
INSERT INTO identity.session VALUES
 (digest(repeat('76',32),'sha256'),'75555555-5555-4555-8555-555555555555',
  '76666666-6666-4666-8666-666666666666','2099-01-01',NULL);
INSERT INTO catalog.program(program_id,name,listed) VALUES ('legacy-practical','Legacy practical qualification',true);
INSERT INTO identity.platform_catalog_manager(tenant_id,user_id) VALUES
 ('75555555-5555-4555-8555-555555555555','76666666-6666-4666-8666-666666666666');
INSERT INTO curriculum.inventory(program_id,version,document) VALUES
 ('legacy-practical','1','{"program":"legacy-practical","version":"1","domains":[{"id":"operations","objectives":[{"id":"verify-integrity","competency":"Verify published integrity evidence"}]}]}');
INSERT INTO content.lesson(program_id,curriculum_version,objective_id,lesson_id,revision,locale,title,body,source_urls,edition_id)
VALUES ('legacy-practical','1','verify-integrity','integrity-check',1,'pt-BR','Integrity check','Compare a published digest.',ARRAY['https://example.invalid/integrity'],'71111111-1111-4111-8111-111111111111');
INSERT INTO content.approval(program_id,curriculum_version,lesson_id,locale,revision,reviewer,rationale)
VALUES ('legacy-practical','1','integrity-check','pt-BR',1,'fixture','Upgrade fixture approval');
INSERT INTO simulation.scenario(id,program_id,curriculum_version,objective_id,specification,ttl_seconds,approved)
VALUES ('72222222-2222-4222-8222-222222222222','legacy-practical','1','verify-integrity',
 '{"id":"upgrade-integrity","version":1,"title":"Verify integrity","instructions":"Compare the recorded digests."}',300,true);
INSERT INTO simulation.terminal_profile(scenario_fingerprint)
SELECT digest(specification::text,'sha256') FROM simulation.scenario WHERE id='72222222-2222-4222-8222-222222222222';
INSERT INTO examination.practical_blueprint(id,edition_id,scenario_id,title,duration_seconds,available) VALUES
 ('73333333-3333-4333-8333-333333333331','71111111-1111-4111-8111-111111111111','72222222-2222-4222-8222-222222222222','Visible legacy',120,true),
 ('73333333-3333-4333-8333-333333333332','71111111-1111-4111-8111-111111111111','72222222-2222-4222-8222-222222222222','Withdrawn legacy',120,true),
 ('73333333-3333-4333-8333-333333333333','71111111-1111-4111-8111-111111111111','72222222-2222-4222-8222-222222222222','Draft legacy',120,false);
DO $fixture$
BEGIN
 ASSERT (SELECT status FROM examination.start_practical_attempt(repeat('76',32),'73333333-3333-4333-8333-333333333332'))='created';
END
$fixture$;
UPDATE examination.practical_blueprint SET available=false WHERE id='73333333-3333-4333-8333-333333333332';
SQL
db < migrations/0076_practical_blueprint_studio.sql
db <<'SQL'
DO $check$
DECLARE program_uuid uuid; candidate record; original_attempt uuid;
BEGIN
 SELECT public_id INTO STRICT program_uuid FROM catalog.program WHERE program_id='legacy-practical';
 SELECT id INTO STRICT original_attempt FROM simulation.attempt WHERE practical_blueprint_id='73333333-3333-4333-8333-333333333332';
 ASSERT (SELECT count(*) FROM examination.author_practical_blueprints(repeat('76',32),program_uuid))=3;
 SELECT * INTO STRICT candidate FROM examination.author_practical_blueprint(repeat('76',32),program_uuid,'73333333-3333-4333-8333-333333333331');
 ASSERT candidate.available AND candidate.ever_released AND candidate.visibility_version=0 AND candidate.last_rationale IS NULL;
 SELECT * INTO STRICT candidate FROM examination.author_practical_blueprint(repeat('76',32),program_uuid,'73333333-3333-4333-8333-333333333332');
 ASSERT NOT candidate.available AND candidate.ever_released AND candidate.visibility_version=0 AND candidate.last_rationale IS NULL;
 SELECT * INTO STRICT candidate FROM examination.author_practical_blueprint(repeat('76',32),program_uuid,'73333333-3333-4333-8333-333333333333');
 ASSERT NOT candidate.available AND NOT candidate.ever_released AND candidate.visibility_version=0;
 ASSERT (SELECT attempt_id FROM examination.start_practical_attempt(repeat('76',32),'73333333-3333-4333-8333-333333333332') WHERE status='replayed')=original_attempt;
 UPDATE examination.practical_blueprint SET available=false WHERE id='73333333-3333-4333-8333-333333333331';
 UPDATE examination.practical_blueprint SET available=false WHERE id='73333333-3333-4333-8333-333333333331';
 SELECT * INTO STRICT candidate FROM examination.author_practical_blueprint(repeat('76',32),program_uuid,'73333333-3333-4333-8333-333333333331');
 ASSERT NOT candidate.available AND candidate.ever_released AND candidate.visibility_version=1 AND candidate.last_rationale IS NULL;
END
$check$;
SELECT 'Legacy practical draft, visible blueprint, withdrawn owned attempt, and operator visibility CAS upgraded correctly.';
SQL
