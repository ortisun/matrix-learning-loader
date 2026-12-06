-- Read-only oracle for the disposable browser drill. The browser supplies the
-- exact learner-created identifiers. Reject missing, unlinked or duplicate evidence.
WITH attempt AS (
    SELECT lab.* FROM simulation.attempt lab
    WHERE lab.id=:'attempt'::uuid AND lab.edition_id=:'edition'::uuid
      AND lab.state='completed' AND lab.cleaned_at IS NOT NULL
      AND lab.result->>'score'='70' AND lab.result->>'maximum'='100'
), evidence AS (
    SELECT attempt.*,submission.evidence,submission.sealed_at,submission.accepted_at
    FROM attempt JOIN simulation.submission submission ON submission.attempt_id=attempt.id
    WHERE submission.sealed_at<=submission.accepted_at
), mistake AS (
    SELECT entry.* FROM workspace.mistake_entry entry JOIN attempt ON entry.lab_attempt=attempt.id
    WHERE entry.entry_id=:'entry'::uuid AND entry.source_kind='lab'
      AND (entry.tenant_id,entry.learner_id)=(attempt.tenant_id,attempt.learner_id)
      AND (entry.program_id,entry.curriculum_version,entry.objective_id)=('cks','1.37','setup-5')
      AND entry.category='procedure' AND entry.revision=2 AND entry.note<>''
), note AS (
    SELECT saved.* FROM workspace.note saved JOIN attempt USING(edition_id,tenant_id)
    WHERE saved.author_id=attempt.learner_id AND saved.body<>''
), diagrams AS (
    SELECT saved.* FROM workspace.diagram_revision saved JOIN attempt USING(edition_id,tenant_id)
    WHERE saved.author_id=attempt.learner_id
), recall AS (
    SELECT card.*,to_jsonb(review) AS decision
    FROM memory.card card JOIN attempt USING(tenant_id,learner_id)
    JOIN memory.review review ON review.card_id=card.id
    WHERE ((card.id=:'personal_card'::uuid AND card.edition_id=attempt.edition_id AND card.mistake_entry_id IS NULL)
        OR (card.id=:'remedial_card'::uuid AND card.mistake_entry_id=(SELECT entry_id FROM mistake)))
      AND review.sequence=1 AND review.rating=3 AND review.elapsed_days=0 AND review.predicted_recall IS NULL
      AND review.scheduler LIKE 'fsrs-rs/%' AND cardinality(review.parameters)>0
      AND review.due_at=review.reviewed_at+interval '24 hours'*review.interval_days
), plan AS (
    SELECT day.* FROM study_planner.day_plan day JOIN attempt USING(tenant_id,learner_id)
    WHERE day.activity_reason='lab' AND day.activity_source=attempt.id AND day.activity_edition=attempt.edition_id
      AND day.activity_objective='setup-5' AND day.program_id='cks' AND day.curriculum_version='1.37'
), preference AS (
    SELECT settings.* FROM study_planner.preference settings JOIN plan USING(tenant_id,learner_id)
    WHERE (settings.program_id,settings.curriculum_version,settings.daily_minutes)=(plan.program_id,plan.curriculum_version,10)
)
SELECT encode(digest(jsonb_build_array(
    (SELECT to_jsonb(e) FROM evidence e), (SELECT to_jsonb(m) FROM mistake m), (SELECT to_jsonb(n) FROM note n),
    (SELECT jsonb_agg(to_jsonb(d) ORDER BY provider) FROM diagrams d),
    (SELECT jsonb_agg(to_jsonb(r) ORDER BY id) FROM recall r), (SELECT to_jsonb(p) FROM plan p),
    (SELECT to_jsonb(p) FROM preference p)
)::text,'sha256'),'hex')
WHERE (SELECT count(*) FROM evidence)=1 AND (SELECT count(*) FROM mistake)=1
  AND (SELECT count(*) FROM note)=1 AND (SELECT count(*) FROM recall)=2
  AND (SELECT count(*) FROM plan)=1 AND (SELECT count(*) FROM preference)=1
  AND (SELECT array_agg(provider ORDER BY provider) FROM diagrams WHERE revision=1)=ARRAY['bpmn','drawio','excalidraw'];
