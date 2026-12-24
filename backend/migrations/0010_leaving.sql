-- Accounts that may sign in: not disabled, and of nobody whose last day has passed. Access so
-- ends by date, with no job that could fail to run.
CREATE VIEW live_accounts AS
SELECT u.* FROM users u
WHERE u.disabled_at IS NULL AND NOT EXISTS (
    SELECT 1 FROM employees e CROSS JOIN company c
    WHERE e.user_id = u.id AND e.last_day < (now() AT TIME ZONE c.time_zone)::date);

ALTER TABLE employees
    ADD COLUMN erased_at timestamptz,
    ADD CONSTRAINT employees_erased_after_leaving CHECK (erased_at IS NULL OR last_day IS NOT NULL);

-- The history stays append only, with one exception: erasing a person empties the notes.
DROP TRIGGER job_changes_append_only ON job_changes;
CREATE TRIGGER job_changes_append_only BEFORE DELETE OR TRUNCATE ON job_changes
    FOR EACH STATEMENT EXECUTE FUNCTION job_changes_are_append_only();

CREATE FUNCTION job_changes_only_lose_notes() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
    IF NEW.note IS NULL AND to_jsonb(NEW) - 'note' = to_jsonb(OLD) - 'note'
       AND EXISTS (SELECT 1 FROM employees WHERE id = OLD.employee_id AND erased_at IS NOT NULL) THEN
        RETURN NEW;
    END IF;
    RAISE EXCEPTION 'job history cannot be changed';
END $$;
CREATE TRIGGER job_changes_erasure BEFORE UPDATE ON job_changes
    FOR EACH ROW EXECUTE FUNCTION job_changes_only_lose_notes();
