-- Synthetic content used to verify publication and answer secrecy.
INSERT INTO assessment.item_version(
    program_id,curriculum_version,objective_id,item_id,revision,locale,stem,options,policy,authoritative_references
)
SELECT 'cks','1.37','cluster-hardening-1',item_id,1,locale,
       CASE WHEN item_id='qa-draft' THEN 'draft-question-sentinel'
            WHEN locale='pt-BR' THEN 'Qual recurso declara permissões em um namespace?'
            ELSE 'Which resource declares permissions in a namespace?' END,
       '[{"id":"role","text":"Role"},{"id":"node","text":"Node"}]'::jsonb,
       'single-choice-exact/1',ARRAY['https://kubernetes.io/docs/reference/access-authn-authz/rbac/']
FROM unnest(ARRAY['en-US','pt-BR']) AS l(locale)
CROSS JOIN unnest(ARRAY['qa-practice','qa-draft']) AS i(item_id);

INSERT INTO assessment.item_key(
    program_id,curriculum_version,objective_id,item_id,revision,locale,correct_option_id,correct_feedback,incorrect_feedback
)
SELECT program_id,curriculum_version,objective_id,item_id,revision,locale,
       'role','reviewed-answer-sentinel','incorrect-feedback-sentinel'
FROM assessment.item_version WHERE item_id IN ('qa-practice','qa-draft');

INSERT INTO assessment.approval(program_id,curriculum_version,objective_id,item_id,revision,locale,rationale)
SELECT program_id,curriculum_version,objective_id,item_id,revision,locale,'Synthetic assessment test'
FROM assessment.item_version WHERE item_id='qa-practice';
