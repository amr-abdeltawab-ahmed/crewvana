-- Money is minor units, percentages are basis points.
CREATE TABLE pay_components (
    id uuid PRIMARY KEY DEFAULT uuidv7(),
    name text NOT NULL CHECK (length(name) BETWEEN 1 AND 200),
    name_ar text,
    kind text NOT NULL CHECK (kind IN ('earning', 'deduction')),
    amount_minor bigint,
    percent_bp int,
    CHECK (num_nonnulls(amount_minor, percent_bp) = 1),
    CHECK (coalesce(amount_minor, percent_bp) >= 0)
);

CREATE TABLE employee_components (
    employee_id uuid NOT NULL REFERENCES employees ON DELETE CASCADE,
    component_id uuid NOT NULL REFERENCES pay_components,
    PRIMARY KEY (employee_id, component_id)
);

CREATE TABLE pay_rules (
    id uuid PRIMARY KEY DEFAULT uuidv7(),
    name text NOT NULL CHECK (length(name) BETWEEN 1 AND 200),
    name_ar text,
    cap_minor bigint CHECK (cap_minor >= 0),
    brackets jsonb NOT NULL,
    position int NOT NULL,
    enabled bool NOT NULL
);

CREATE TABLE payroll_runs (
    id uuid PRIMARY KEY DEFAULT uuidv7(),
    period date NOT NULL CHECK (extract(day FROM period) = 1),
    status text NOT NULL DEFAULT 'draft' CHECK (status IN ('draft', 'finalized')),
    created_by uuid NOT NULL,
    created_at timestamptz NOT NULL DEFAULT now(),
    finalized_by uuid,
    finalized_at timestamptz,
    CHECK ((status = 'finalized') = (finalized_at IS NOT NULL)),
    CONSTRAINT payroll_runs_one_per_period UNIQUE (period)
);
CREATE UNIQUE INDEX payroll_runs_one_draft ON payroll_runs ((true)) WHERE status = 'draft';

CREATE TABLE payslips (
    id uuid PRIMARY KEY DEFAULT uuidv7(),
    run_id uuid NOT NULL REFERENCES payroll_runs ON DELETE CASCADE,
    employee_id uuid NOT NULL REFERENCES employees,
    employee_name text NOT NULL,
    position_title text,
    position_title_ar text,
    work_days smallint[] NOT NULL,
    period_half_days int NOT NULL CHECK (period_half_days > 0),
    paid_half_days int NOT NULL CHECK (paid_half_days >= 0),
    unpaid_half_days int NOT NULL CHECK (unpaid_half_days >= 0),
    base_minor bigint NOT NULL,
    gross_minor bigint NOT NULL CHECK (gross_minor >= 0),
    deductions_minor bigint NOT NULL CHECK (deductions_minor >= 0),
    net_minor bigint NOT NULL CHECK (net_minor >= 0),
    CHECK (net_minor = gross_minor - deductions_minor),
    UNIQUE (run_id, employee_id)
);
CREATE INDEX payslips_employee ON payslips (employee_id);

CREATE TABLE payslip_lines (
    id uuid PRIMARY KEY DEFAULT uuidv7(),
    payslip_id uuid NOT NULL REFERENCES payslips ON DELETE CASCADE,
    position int NOT NULL,
    kind text NOT NULL CHECK (kind IN ('earning', 'deduction')),
    label text NOT NULL,
    label_ar text,
    amount_minor bigint NOT NULL,
    -- Set on component lines only: a later correction recalculates from them.
    fixed_minor bigint,
    percent_bp int
);
CREATE INDEX payslip_lines_payslip ON payslip_lines (payslip_id, position);

CREATE TABLE pay_adjustments (
    id uuid PRIMARY KEY DEFAULT uuidv7(),
    employee_id uuid NOT NULL REFERENCES employees,
    amount_minor bigint NOT NULL CHECK (amount_minor <> 0),
    reason text NOT NULL CHECK (length(reason) BETWEEN 1 AND 500),
    source text NOT NULL CHECK (source IN ('manual', 'correction')),
    for_period date,
    -- Set at finalization.
    run_id uuid REFERENCES payroll_runs,
    created_by uuid NOT NULL,
    created_at timestamptz NOT NULL DEFAULT now(),
    CHECK ((source = 'correction') = (for_period IS NOT NULL))
);
CREATE INDEX pay_adjustments_unapplied ON pay_adjustments (employee_id) WHERE run_id IS NULL;
CREATE UNIQUE INDEX pay_adjustments_one_pending_correction ON pay_adjustments (employee_id, for_period)
    WHERE source = 'correction' AND run_id IS NULL;

-- A finalized run, its payslips, lines and applied adjustments never change.
CREATE FUNCTION payroll_frozen() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
    RAISE EXCEPTION 'payroll run is finalized'
        USING ERRCODE = 'check_violation', CONSTRAINT = 'payroll_run_frozen';
END $$;
CREATE TRIGGER payroll_runs_frozen BEFORE UPDATE OR DELETE ON payroll_runs
    FOR EACH ROW WHEN (OLD.status = 'finalized') EXECUTE FUNCTION payroll_frozen();
CREATE TRIGGER pay_adjustments_frozen BEFORE UPDATE OR DELETE ON pay_adjustments
    FOR EACH ROW WHEN (OLD.run_id IS NOT NULL) EXECUTE FUNCTION payroll_frozen();

-- The parent run is locked whatever its status, so that it cannot be finalized meanwhile.
CREATE FUNCTION payslip_rows_frozen() RETURNS trigger LANGUAGE plpgsql AS $$
DECLARE
    ids uuid[] := '{}';
    frozen bool;
BEGIN
    IF TG_OP <> 'INSERT' THEN ids := ids || (to_jsonb(OLD) ->> TG_ARGV[0])::uuid; END IF;
    IF TG_OP <> 'DELETE' THEN ids := ids || (to_jsonb(NEW) ->> TG_ARGV[0])::uuid; END IF;
    IF TG_TABLE_NAME = 'payslip_lines' THEN
        ids := ARRAY(SELECT run_id FROM payslips WHERE id = ANY (ids));
    END IF;
    SELECT bool_or(status = 'finalized') INTO frozen
        FROM (SELECT status FROM payroll_runs WHERE id = ANY (ids) FOR SHARE) runs;
    IF frozen THEN
        RAISE EXCEPTION 'payroll run is finalized'
            USING ERRCODE = 'check_violation', CONSTRAINT = 'payroll_run_frozen';
    END IF;
    IF TG_OP = 'DELETE' THEN RETURN OLD; END IF;
    RETURN NEW;
END $$;
CREATE TRIGGER payslips_frozen BEFORE INSERT OR UPDATE OR DELETE ON payslips
    FOR EACH ROW EXECUTE FUNCTION payslip_rows_frozen('run_id');
CREATE TRIGGER payslip_lines_frozen BEFORE INSERT OR UPDATE OR DELETE ON payslip_lines
    FOR EACH ROW EXECUTE FUNCTION payslip_rows_frozen('payslip_id');
