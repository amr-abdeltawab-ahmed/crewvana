CREATE EXTENSION IF NOT EXISTS btree_gist;

-- Someone invited has no password yet.
ALTER TABLE users ALTER COLUMN password_hash DROP NOT NULL;

CREATE TABLE tokens (
    token_hash bytea PRIMARY KEY,
    user_id uuid NOT NULL REFERENCES users ON DELETE CASCADE,
    purpose text NOT NULL CHECK (purpose IN ('invite', 'reset')),
    expires_at timestamptz NOT NULL,
    used_at timestamptz
);
CREATE INDEX tokens_user ON tokens (user_id);

CREATE TABLE employees (
    id uuid PRIMARY KEY DEFAULT uuidv7(),
    number int GENERATED ALWAYS AS IDENTITY UNIQUE,
    user_id uuid UNIQUE REFERENCES users ON DELETE SET NULL,
    full_name text NOT NULL CHECK (length(full_name) BETWEEN 1 AND 200),
    work_email text,
    manager_id uuid REFERENCES employees,
    hire_date date NOT NULL,
    CHECK (manager_id <> id)
);
CREATE INDEX employees_manager ON employees (manager_id);
CREATE INDEX employees_name ON employees (full_name, id);

CREATE TABLE employee_private (
    employee_id uuid PRIMARY KEY REFERENCES employees ON DELETE CASCADE,
    birth_date date,
    personal_email text,
    phone text,
    address text,
    emergency_contact text,
    national_id_sealed bytea,
    bank_account_sealed bytea
);

CREATE TABLE contracts (
    id uuid PRIMARY KEY DEFAULT uuidv7(),
    employee_id uuid NOT NULL REFERENCES employees,
    kind text NOT NULL CHECK (kind IN ('permanent', 'fixed_term', 'intern', 'contractor')),
    during daterange NOT NULL CHECK (NOT isempty(during) AND lower_inc(during)),
    monthly_salary_minor bigint NOT NULL CHECK (monthly_salary_minor >= 0),
    CONSTRAINT contracts_no_overlap EXCLUDE USING gist (employee_id WITH =, during WITH &&)
);

CREATE TABLE emails (
    id uuid PRIMARY KEY DEFAULT uuidv7(),
    to_address text NOT NULL,
    subject text NOT NULL,
    body text NOT NULL,
    attempts int NOT NULL DEFAULT 0,
    send_after timestamptz NOT NULL DEFAULT now(),
    sent_at timestamptz,
    failed_at timestamptz,
    last_error text
);
CREATE INDEX emails_due ON emails (send_after) WHERE sent_at IS NULL AND failed_at IS NULL;

-- Ids and field names, never values. No foreign keys: the trail outlives what it mentions.
CREATE TABLE audit_log (
    id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    at timestamptz NOT NULL DEFAULT now(),
    actor_user_id uuid NOT NULL,
    action text NOT NULL,
    employee_id uuid,
    entity text NOT NULL,
    entity_id uuid,
    fields text[] NOT NULL
);

CREATE FUNCTION audit_log_is_append_only() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
    RAISE EXCEPTION 'the audit log cannot be changed';
END $$;
CREATE TRIGGER audit_log_append_only BEFORE UPDATE OR DELETE OR TRUNCATE ON audit_log
    FOR EACH STATEMENT EXECUTE FUNCTION audit_log_is_append_only();
