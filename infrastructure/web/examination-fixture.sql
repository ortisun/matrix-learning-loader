-- Synthetic fixed exam for the disposable browser harness.
BEGIN;
INSERT INTO assessment.item_version(program_id,curriculum_version,objective_id,item_id,revision,locale,stem,options,policy,authoritative_references)
VALUES
 ('cks','1.37','setup-5','qa-timed-exam-1',1,'pt-BR','Qual princípio limita permissões?',
  '[{"id":"least","text":"Privilégio mínimo"},{"id":"all","text":"Acesso irrestrito"}]','single-choice-exact/1',ARRAY['https://example.invalid/exam']),
 ('cks','1.37','setup-5','qa-timed-exam-2',1,'pt-BR','Qual recurso vincula permissões?',
  '[{"id":"binding","text":"RoleBinding"},{"id":"node","text":"Node"}]','single-choice-exact/1',ARRAY['https://example.invalid/exam']);
INSERT INTO assessment.item_key(program_id,curriculum_version,objective_id,item_id,revision,locale,correct_option_id,correct_feedback,incorrect_feedback)
VALUES
 ('cks','1.37','setup-5','qa-timed-exam-1',1,'pt-BR','least','O princípio do privilégio mínimo concede apenas as permissões necessárias para a tarefa.','O acesso irrestrito amplia o impacto de credenciais comprometidas.'),
 ('cks','1.37','setup-5','qa-timed-exam-2',1,'pt-BR','binding','Um RoleBinding concede as permissões de um papel dentro de um namespace.','Um Node representa uma máquina que executa cargas de trabalho.');
INSERT INTO assessment.approval(program_id,curriculum_version,objective_id,item_id,revision,locale,rationale)
SELECT program_id,curriculum_version,objective_id,item_id,revision,locale,'Synthetic timed-practice fixture'
FROM assessment.item_version WHERE program_id='cks' AND item_id IN ('qa-timed-exam-1','qa-timed-exam-2');
INSERT INTO examination.blueprint(id,program_id,curriculum_version,locale,title,duration_seconds,access_profile)
VALUES
 ('90000000-0000-4000-8000-000000000028','cks','1.37','pt-BR','Simulado teórico de demonstração',600,'timed-practice/1'),
 ('90000000-0000-4000-8000-000000000029','cks','1.37','pt-BR','Simulado estrito de demonstração',600,'strict-theory-closed-book/1'),
 ('90000000-0000-4000-8000-000000000030','cks','1.37','pt-BR','Simulado estrito para expiração',600,'strict-theory-closed-book/1'),
 ('90000000-0000-4000-8000-000000000031','cks','1.37','pt-BR','Simulado automático de demonstração',600,'timed-practice/1');
INSERT INTO examination.blueprint_item(blueprint_id,ordinal,item_uuid)
SELECT blueprint.id,CASE item.item_id WHEN 'qa-timed-exam-1' THEN 1 ELSE 2 END,item.item_uuid
FROM examination.blueprint blueprint CROSS JOIN assessment.item_version item
WHERE blueprint.id IN ('90000000-0000-4000-8000-000000000028',
                      '90000000-0000-4000-8000-000000000029',
                      '90000000-0000-4000-8000-000000000030',
                      '90000000-0000-4000-8000-000000000031')
  AND item.item_id IN ('qa-timed-exam-1','qa-timed-exam-2');
UPDATE examination.blueprint SET available=true
WHERE id IN ('90000000-0000-4000-8000-000000000028',
             '90000000-0000-4000-8000-000000000029',
             '90000000-0000-4000-8000-000000000030',
             '90000000-0000-4000-8000-000000000031');
COMMIT;
