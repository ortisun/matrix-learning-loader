-- Synthetic profile for the disposable browser acceptance fixture.
-- One graded practice item provides one of the CKS inventory's 26 objectives.
INSERT INTO analytics.readiness_profile (
    program_id,curriculum_version,revision,window_days,coverage_minimum_percent,
    practice_weight,exams_weight,practical_weight,recall_weight,
    practice_minimum_samples,exams_minimum_samples,practical_minimum_samples,recall_minimum_samples
)
VALUES ('cks','1.37',1,30,3,100,0,0,0,1,0,0,0);
