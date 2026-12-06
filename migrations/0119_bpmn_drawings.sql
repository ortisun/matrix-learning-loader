BEGIN;

-- BPMN 2.0 process models (ADR 0031) join Excalidraw and Draw.io as a
-- drawing provider, for lesson drawings and notebook drawings. Generated
-- evidence maps keep their two providers.
ALTER TABLE workspace.diagram_revision DROP CONSTRAINT diagram_revision_provider_check;
ALTER TABLE workspace.diagram_revision ADD CONSTRAINT diagram_revision_provider_check
    CHECK (provider IN ('excalidraw','drawio','bpmn'));

ALTER TABLE workspace.drawing DROP CONSTRAINT drawing_provider_check;
ALTER TABLE workspace.drawing ADD CONSTRAINT drawing_provider_check
    CHECK (provider IN ('excalidraw','drawio','bpmn'));

COMMIT;
