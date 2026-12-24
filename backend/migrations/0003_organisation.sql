CREATE TABLE departments (
    id uuid PRIMARY KEY DEFAULT uuidv7(),
    name text NOT NULL CHECK (length(name) BETWEEN 1 AND 200),
    name_ar text
);
-- "Sales" and "sales" are one department.
CREATE UNIQUE INDEX departments_name_key ON departments (lower(name));

CREATE TABLE positions (
    id uuid PRIMARY KEY DEFAULT uuidv7(),
    title text NOT NULL CHECK (length(title) BETWEEN 1 AND 200),
    title_ar text
);
CREATE UNIQUE INDEX positions_title_key ON positions (lower(title));

ALTER TABLE employees
    ADD COLUMN department_id uuid REFERENCES departments,
    ADD COLUMN position_id uuid REFERENCES positions,
    -- Set when someone leaves ; the org chart already passes over them.
    ADD COLUMN last_day date CHECK (last_day >= hire_date);
CREATE INDEX employees_department ON employees (department_id);
CREATE INDEX employees_position ON employees (position_id);

-- manager_id, its CHECK and its index came with 0002. The lock makes two changes of the
-- reporting line take turns, so that neither misses what the other wrote.
CREATE FUNCTION employees_no_cycle() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
    PERFORM pg_advisory_xact_lock(hashtext('reporting_line'));
    IF EXISTS (WITH RECURSIVE up(id) AS (
                   SELECT NEW.manager_id
                   UNION SELECT e.manager_id FROM employees e JOIN up ON e.id = up.id WHERE e.manager_id IS NOT NULL)
               SELECT 1 FROM up WHERE id = NEW.id) THEN
        RAISE EXCEPTION 'reporting line cycle' USING ERRCODE = 'check_violation', CONSTRAINT = 'employees_no_cycle';
    END IF;
    RETURN NEW;
END $$;
CREATE TRIGGER employees_no_cycle BEFORE INSERT OR UPDATE OF manager_id ON employees
    FOR EACH ROW WHEN (NEW.manager_id IS NOT NULL) EXECUTE FUNCTION employees_no_cycle();
