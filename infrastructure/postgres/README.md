# PostgreSQL compatibility and recovery experiment

Run from this directory with Bash, curl, uuidgen and a BuildKit-enabled Docker engine. The scripts build locally tagged images. The recovery drill allocates disposable Docker volumes, runs isolated containers without network interfaces other than loopback, and removes its containers and volumes on exit. The default initialization database is postgres.

```sh
./build.sh 17.12
./verify.sh
./build.sh 17.11
./verify.sh matrix-learning-postgres:17.11 matrix-learning-postgres:17.12
./verify-app.sh
```

`verify-app.sh` is the application recovery drill. It migrates the current real schema, takes a
verified physical base backup, writes representative tenant-private notes, a diagram, memory,
sealed practical evidence, an unpublished curriculum and lesson edition, editorial and visibility decisions, a reviewed question and its private material, two exam attempts, and pending source/lab work through WAL, then records a named restore
point. After deliberately deleting those records, it recovers a fresh network-isolated server to
the restore point and compares deterministic source/restored fingerprints. All containers and
volumes use a UUID prefix and are removed on exit; the drill never attaches to an existing server.

## Inputs and license records

The official Debian Trixie image is pinned by digest. Architecture-specific lock files pin PGDG package revisions and SHA-256 digests. The six bundled extensions follow the pinned PostgreSQL build. Both package metadata and upstream software versions matter. In particular, PGDG distributes the AGE build as **1.7.0~rc0** even though its SQL extension reports **1.7.0**. This is a discovery candidate requiring production qualification.

| Component | 17.12 package or SQL version | License record |
|---|---|---|
| PostgreSQL and contrib | 17.12-1.pgdg13+1 | PostgreSQL license and file-specific notices |
| Apache AGE | 1.7.0~rc0-1.pgdg13+2 | Apache-2.0, PostgreSQL and file-specific notices |
| pgvector | 0.8.7-2.pgdg13+1 | PostgreSQL license |
| pg_cron | 1.6.8-2.pgdg13+1, SQL version 1.6 | PostgreSQL license and bundled cron notices |
| Contrib SQL extensions | pg_stat_statements 1.11, pg_trgm 1.6, pgcrypto 1.3, unaccent 1.1, btree_gin 1.3, btree_gist 1.7 | PostgreSQL package copyright file |

The installed packages retain their full notices under /usr/share/doc. Review those files for redistribution. Package indexes and upstream release information are available from [PGDG](https://apt.postgresql.org/), [Apache AGE](https://github.com/apache/age/releases), [pgvector](https://github.com/pgvector/pgvector) and [pg_cron](https://github.com/citusdata/pg_cron/releases).

## Observed results

On 2026-11-29 both runs passed on Docker Engine 29.9.3, Linux ARM64. Each run verified a physical base backup with pg_verifybackup. After the backup, the fixture created three embeddings with distinct binary artifacts, an AGE edge and a real cron job that enqueued a fixed lease token. The harness recorded a named restore point, deleted the concept rows in a later transaction, archived WAL and stopped the primary. A fresh server recovered to the named point and promoted.

In both runs the restored parameterized Cypher query returned prerequisite 2. Tenant 10's exact vector search returned IDs 1 and 2 in that order. All three SHA-256 artifact digests, the lease record and the installed SQL extension versions matched the source fingerprint. The post-target deletion was excluded. The 17.11 drill exercised a PostgreSQL minor upgrade and changed extension package revisions within unchanged SQL extension versions.

AMD64 package locks are included. Execution evidence currently covers ARM64. Production qualification still requires independent encrypted backup storage, retention, measured RPO/RTO under representative load, tenant authorization tests, replication/failover, and major PostgreSQL or extension SQL-version migration drills.

## Application recovery result

The 0066 recovery drill restored the exact HTTP histogram window and timestamps to the
point before a simulated deletion. A reporting-only role read matching fingerprints
from the original and restored instances.

The 0067 drill recovered the exact timestamps, counts and ages of all six rows of a
worker queue observation. The restricted reporting role matched the original sample
fingerprint after a simulated deletion.

The 0068 drill recovered an exact worker execution histogram window. The reporting role
read the same workload, outcome, time bounds and counts after the simulated deletion.

The 0069 drill recovered an exact gateway attachment histogram window. A reporting-only
role matched its phase, outcome, counts and timestamps after the simulated deletion.

The 0070 drill recovered the scoped dashboard's active UTC dates, exact grade and review
counts, and objective comparisons. The source and restored reports matched under the
restricted learner reader.

The 0071 drill recovered an exact fingerprint of private FSRS forecast aggregates after
deletion of the originating cards on the primary. The restricted learner reader recovered
the same model group, paired review count, and probability sums.

The application recovery drill also compares the complete ordered FSRS review decisions and
the latest schedule for an owned card. The scoped reader recovered both decisions, the exact
parameter set, memory state and due date after point-in-time recovery.

The 0072 drill recovered a graded strict simulation and the earlier assignments used to
classify its question. A restricted learner reader recovered the exact comparison digest.
Deleting the strict result on the primary removed its counts from the report.

The 0073 drill saved a strict answer with the autosave function and repeated the same
request at its original revision. Both requests acknowledged revision 1. Recovery read
the same selected answer, flag and revision and enforced the restored attempt's study restriction.

The 0074 drill restored the exact browser-authored exam configuration, pinned question
revision and publication state through a restricted reader. The author and publication
audit fingerprint matched the source. The restored report excluded a withdrawal that was
committed on the primary after the restore point.

The 0075 drill restored a timed practical examination attempt after deletion on the primary.
The restricted reader recovered the same attempt ID, configured duration, absolute deadline
and sealed grade digest. A different membership received no result.

The 0076 drill restored the practical blueprint's approved edition revision, exact scenario
fingerprint, publication version and recorded reason before a later withdrawal. Run
`./verify-practical-studio-upgrade.sh` to check existing drafts, published blueprints and
withdrawn blueprints with owned attempts across the 0075 to 0076 migration. The separate
upgrade drill also checks that an operator update advances the same visibility version.

The scenario studio drill recovered a reviewed scenario's exact document, review digest, revision,
time limit and rationale, along with the matching qualification report and timestamp. The
restricted reviewer saw the passing status. A terminal fingerprint registered on the primary
after the restore point was absent after recovery. Run `./verify-scenario-qualification-upgrade.sh`
to verify held availability, existing attempt replay, requalification and withdrawal across
the 0077 to 0078 upgrade.

The qualification queue drill restored an unclaimed artifact revision that was cancelled on the
primary after the restore point. The restricted restored worker claimed the exact document and
recorded a bounded retry. `./verify-scenario-qualification-queue-upgrade.sh` checks selective
backfill, concurrent claims and removal of the pre-queue grants across the 0078 to 0079 upgrade.
It exercises a direct call with a legacy worker login and confirms that only a leased completion
from that login can record evidence.

The legacy scenario adoption drill restored the original scenario UUID, the audit of its previous
approval state and the queued material digest. A cancellation made after the restore point stayed
on the primary. The restricted worker claimed the adopted revision by UUID after recovery.

On 2026-11-30, `./verify-app.sh` passed with the pinned PostgreSQL 17.12 image and migrations
through 0080. The restricted reader recovered the same agent-memory episode with its exact source, receipt and retention dates. Deleting the original job after the restore point removed that episode from the primary. A consented MCP credential recovered the same scoped lesson digest under a restricted runtime role. Revocation performed after the restore point denied access on the original primary. The isolated restored instance also denied the recovered credential after the operator revoked restored grants. The independently approved generated lesson retained the exact manuscript, reviewer rationale and source snapshot under the scoped reviewer role. The same editorial record remained after private generation deletion on the primary. The generated Draw.io document recovered its native bytes and source lineage with a matching fingerprint. Deleting the generation job on the primary after the restore point removed the lineage and preserved the drawing. The generated flashcard recovered its edited content, cited draft lineage, source digest and first review with a matching fingerprint. The readiness report recovered its profile revision and evidence digest under the restricted reader role. An intentionally different profile revision committed after the restore point was absent from the restored report. The scoped reader recovered the same personal note link and its incoming and outgoing directions. A session from another tenant received the missing-record response. `pg_verifybackup` accepted the physical backup. WAL recovery restored the exact recorded terminal operation deadline and its sealed laboratory submission. The attempt without terminal operations retained a null deadline. A restricted reader recovered both visual flashcard PNG digests, the original lesson and the pending review at 91% desired retention. A foreign membership received no image bytes. The restored prerequisite set retained the approved material digest. The recovered Apache AGE edge matched the dependent and prerequisite objectives, release revision, and digest. An owned retrieval evidence set recovered both source items, its graph path and the exact manifest digest. The restored context reproduced its private excerpt and graph path with the same digest. A foreign session returned the missing-record response from both reads. The generation fixture recovered the model approval, confirmed draft, citation digest, Library history and tool execution receipt. Deleting the generation job removed its tool record on the primary after the restore point. The restored worker role obtained new tool authorization and completed the restored queued request. The restored learner evidence report
matched the source counts and digest. The study plan retained its revision, optional target date and original pending review. The stored recommendation retained its practice result. The planner derived the same current laboratory recommendation from the restored grades. Its seven future dates and next-due review counts also matched the source, as did the learner's named time zone and seven weekday budgets. Recovery also reproduced the private
record digest, two
notes, one archived note revision, two diagrams, three cards, three reviews, two lab attempts, one sealed
submission and two scored practice assessments. A restricted role saw the completed practical and theoretical evidence in `owner-a`'s scope. In `owner-b`'s scope it saw the queued laboratory and neither result. One pending source verification and one
queued lab attempt also survived. The restored catalog manager could read the recovery program, its unpublished curriculum version and the exact lesson draft. The editorial review retained its actor, material digest and rationale. Both visibility changes survived and the program remained withdrawn at listing version 2. The question's edition ID, private material digest, approval rationale, and separate author and reviewer attributions matched the source. One examination retained its saved answer, flag and revision. A separate examination retained its finalized score and full result hash. The active strict fixture retained its answer and continued to restrict the learner's second membership without disclosing the attempt identifier. The recovered server reported `17.12 (Debian
17.12-1.pgdg13+1)`. A sealed deadline result retained its score, provenance and full result hash. The isolated recovery worker role successfully finalized a separate attempt that had expired before the restore point. The practice notebook fixture restored its entry ID, original question revision, answers, category and note digest. The lab notebook fixture restored the exact attempt, its original 70/100 score, criterion scores, classification and note. The restricted reader could see both entries only in the original owner scope. The remedial flashcard returned to the queue with its original entry link, text digest and 90% retention target.

This local result does not qualify production recovery. Remaining gaps are encrypted off-host
backup retention, scheduled restore automation, measured RPO/RTO under representative load,
replication and failover exercises, credential/key recovery, and major-version migration drills.
