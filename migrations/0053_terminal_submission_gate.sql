BEGIN;

-- A durable ceiling for already admitted terminal writes/resizes. Keep it when
-- submission revokes the writer lease: a worker must wait before sealing.
-- NULL preserves the existing capture behavior for attempts with no terminal I/O.
ALTER TABLE simulation.attempt ADD COLUMN terminal_io_until timestamptz;

CREATE FUNCTION simulation.admit_terminal_io(
    requested_attempt uuid, requested_connection uuid, requested_host uuid
)
RETURNS TABLE(io_expires_at timestamptz,authority_time timestamptz)
LANGUAGE plpgsql SECURITY DEFINER SET search_path=pg_catalog AS $function$
DECLARE granted record;
BEGIN
    -- The existing authority owns exact session, host, runtime generation and
    -- strict-exam checks. Its attempt-row lock remains held through this update,
    -- serializing admission with submit_lab's ready -> capturing transition.
    SELECT lease.lease_expires_at,lease.authority_time INTO granted
    FROM simulation.renew_terminal_lease(
        requested_attempt,requested_connection,requested_host
    ) AS lease;
    IF NOT FOUND OR granted.lease_expires_at IS NULL
       OR granted.authority_time IS NULL
       OR granted.lease_expires_at<=granted.authority_time THEN
        RETURN;
    END IF;

    io_expires_at:=least(granted.lease_expires_at,granted.authority_time+interval '1 second');
    authority_time:=granted.authority_time;
    UPDATE simulation.attempt AS attempt
    SET terminal_io_until=greatest(attempt.terminal_io_until,io_expires_at)
    WHERE attempt.id=requested_attempt;
    RETURN NEXT;
END
$function$;

CREATE FUNCTION simulation.require_terminal_io_before_seal()
RETURNS trigger LANGUAGE plpgsql SECURITY DEFINER SET search_path=pg_catalog AS $function$
DECLARE watermark timestamptz;
BEGIN
    -- Also serialize direct INSERT callers with admission. NO KEY UPDATE avoids
    -- an unnecessary conflict with foreign-key KEY SHARE locks on this attempt.
    SELECT attempt.terminal_io_until INTO watermark
    FROM simulation.attempt AS attempt WHERE attempt.id=NEW.attempt_id
    FOR NO KEY UPDATE;
    IF watermark IS NOT NULL AND NEW.sealed_at<watermark THEN
        RAISE EXCEPTION 'sealed evidence precedes admitted terminal I/O'
            USING ERRCODE='23514',CONSTRAINT='submission_after_terminal_io';
    END IF;
    RETURN NEW;
END
$function$;

CREATE TRIGGER submission_after_terminal_io
BEFORE INSERT ON simulation.submission
FOR EACH ROW EXECUTE FUNCTION simulation.require_terminal_io_before_seal();

REVOKE ALL ON FUNCTION simulation.admit_terminal_io(uuid,uuid,uuid) FROM PUBLIC;
REVOKE ALL ON FUNCTION simulation.require_terminal_io_before_seal() FROM PUBLIC;

COMMIT;
