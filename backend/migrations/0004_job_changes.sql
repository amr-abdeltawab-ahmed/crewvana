-- One row per change, each the whole of department, position and manager from that day on.
CREATE TABLE job_changes (
    id uuid PRIMARY KEY DEFAULT uuidv7(),
    employee_id uuid NOT NULL REFERENCES employees,
    effective_on date NOT NULL,
    department_id uuid REFERENCES departments,
    position_id uuid REFERENCES positions,
    manager_id uuid REFERENCES employees,
    note text,
    -- No foreign key: the history outlives the account. Null for rows made by this migration.
    recorded_by uuid,
    created_at timestamptz NOT NULL DEFAULT now(),
    CONSTRAINT job_changes_not_own_manager CHECK (manager_id <> employee_id)
);
CREATE INDEX job_changes_employee ON job_changes (employee_id, effective_on);

-- Those already here start their history on the day they were hired.
INSERT INTO job_changes (employee_id, effective_on, department_id, position_id, manager_id)
SELECT id, hire_date, department_id, position_id, manager_id FROM employees;

CREATE FUNCTION job_changes_are_append_only() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
    RAISE EXCEPTION 'job history cannot be changed';
END $$;
CREATE TRIGGER job_changes_append_only BEFORE UPDATE OR DELETE OR TRUNCATE ON job_changes
    FOR EACH STATEMENT EXECUTE FUNCTION job_changes_are_append_only();
