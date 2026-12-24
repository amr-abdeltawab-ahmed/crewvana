-- Amounts are half days. btree_gist came with 0002.
CREATE TABLE leave_types (
    id uuid PRIMARY KEY DEFAULT uuidv7(),
    name text NOT NULL CHECK (length(name) BETWEEN 1 AND 200),
    name_ar text,
    paid bool NOT NULL,
    tracks_balance bool NOT NULL,
    confidential bool NOT NULL,
    annual_half_days int NOT NULL CHECK (annual_half_days BETWEEN 0 AND 732),
    accrual text NOT NULL CHECK (accrual IN ('upfront', 'monthly')),
    carry_cap_half_days int NOT NULL CHECK (carry_cap_half_days BETWEEN 0 AND 732),
    archived_at timestamptz
);
CREATE UNIQUE INDEX leave_types_name_key ON leave_types (lower(name));

CREATE TABLE holidays (
    day date PRIMARY KEY,
    name text NOT NULL CHECK (length(name) BETWEEN 1 AND 200),
    name_ar text
);

-- annual, monthly and entitled are the type's policy when the row was made; carry_cap is the
-- one that limits what this year took over from the year before.
CREATE TABLE leave_balances (
    employee_id uuid NOT NULL REFERENCES employees,
    leave_type_id uuid NOT NULL REFERENCES leave_types,
    year int NOT NULL,
    annual int NOT NULL CHECK (annual >= 0),
    monthly bool NOT NULL,
    carry_cap int NOT NULL CHECK (carry_cap >= 0),
    entitled int NOT NULL CHECK (entitled >= 0),
    carried int NOT NULL CHECK (carried >= 0),
    adjusted int NOT NULL DEFAULT 0,
    pending int NOT NULL DEFAULT 0 CHECK (pending >= 0),
    taken int NOT NULL DEFAULT 0 CHECK (taken >= 0),
    PRIMARY KEY (employee_id, leave_type_id, year),
    CONSTRAINT leave_balances_not_overdrawn CHECK (pending + taken <= entitled + carried + adjusted)
);

-- Why a balance was adjusted; the audit log holds no values.
CREATE TABLE leave_adjustments (
    id uuid PRIMARY KEY DEFAULT uuidv7(),
    employee_id uuid NOT NULL,
    leave_type_id uuid NOT NULL,
    year int NOT NULL,
    half_days int NOT NULL CHECK (half_days <> 0),
    reason text NOT NULL CHECK (length(reason) BETWEEN 1 AND 500),
    -- No foreign key: the record outlives the account.
    created_by uuid NOT NULL,
    created_at timestamptz NOT NULL DEFAULT now(),
    FOREIGN KEY (employee_id, leave_type_id, year) REFERENCES leave_balances
);
CREATE INDEX leave_adjustments_balance ON leave_adjustments (employee_id, year);

CREATE TABLE leave_requests (
    id uuid PRIMARY KEY DEFAULT uuidv7(),
    employee_id uuid NOT NULL REFERENCES employees,
    leave_type_id uuid NOT NULL REFERENCES leave_types,
    start_date date NOT NULL,
    end_date date NOT NULL,
    starts_midday bool NOT NULL,
    ends_midday bool NOT NULL,
    half_days int NOT NULL CHECK (half_days > 0),
    -- The company's week when the request was counted: a later change is for new requests.
    work_days smallint[] NOT NULL,
    status text NOT NULL CHECK (status IN ('pending', 'approved', 'rejected', 'cancelled')),
    private_note text,
    decision_note text,
    created_by uuid NOT NULL,
    decided_by uuid,
    decided_at timestamptz,
    created_at timestamptz NOT NULL DEFAULT now(),
    slots int4range GENERATED ALWAYS AS (int4range(
        (start_date - DATE '2000-01-01') * 2 + starts_midday::int,
        (end_date - DATE '2000-01-01') * 2 + 2 - ends_midday::int)) STORED,
    CHECK (end_date >= start_date),
    CHECK (extract(year FROM start_date) = extract(year FROM end_date)),
    CHECK (status NOT IN ('approved', 'rejected') OR decided_at IS NOT NULL),
    CONSTRAINT leave_requests_not_empty CHECK (NOT isempty(slots)),
    CONSTRAINT leave_requests_no_overlap EXCLUDE USING gist (employee_id WITH =, slots WITH &&)
        WHERE (status IN ('pending', 'approved'))
);
CREATE INDEX leave_requests_employee ON leave_requests (employee_id, start_date);
CREATE INDEX leave_requests_pending ON leave_requests (status) WHERE status = 'pending';
CREATE INDEX leave_requests_approved ON leave_requests (start_date, end_date) WHERE status = 'approved';
