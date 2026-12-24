CREATE TABLE company (
    id int PRIMARY KEY CHECK (id = 1),
    name text NOT NULL CHECK (length(name) BETWEEN 1 AND 200),
    time_zone text NOT NULL,
    currency char(3) NOT NULL,
    currency_decimals smallint NOT NULL CHECK (currency_decimals IN (0, 2, 3)),
    work_days smallint[] NOT NULL CHECK (cardinality(work_days) > 0 AND work_days <@ '{1,2,3,4,5,6,7}'),
    default_locale text NOT NULL CHECK (default_locale IN ('en', 'ar')),
    first_leave_year int NOT NULL
);

CREATE TABLE users (
    id uuid PRIMARY KEY DEFAULT uuidv7(),
    email text NOT NULL UNIQUE CHECK (email = lower(email)),
    password_hash text NOT NULL,
    is_admin bool NOT NULL DEFAULT false,
    is_hr bool NOT NULL DEFAULT false,
    locale text NOT NULL CHECK (locale IN ('en', 'ar')),
    disabled_at timestamptz
);

CREATE TABLE sessions (
    token_hash bytea PRIMARY KEY,
    user_id uuid NOT NULL REFERENCES users ON DELETE CASCADE,
    expires_at timestamptz NOT NULL
);
CREATE INDEX sessions_user ON sessions (user_id);
