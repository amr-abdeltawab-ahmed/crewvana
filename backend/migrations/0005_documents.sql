-- Files are kept in the row, so there is nothing on disk to orphan and one dump holds it all.
-- A medical certificate gets its leave request from a later migration.
CREATE TABLE documents (
    id uuid PRIMARY KEY DEFAULT uuidv7(),
    employee_id uuid NOT NULL REFERENCES employees ON DELETE CASCADE,
    category text NOT NULL CHECK (category IN ('contract', 'identity', 'medical', 'other')),
    name text NOT NULL CHECK (length(name) BETWEEN 1 AND 200),
    content_type text NOT NULL CHECK (content_type IN ('application/pdf', 'image/png', 'image/jpeg')),
    size int NOT NULL CHECK (size BETWEEN 1 AND 10485760),
    content bytea NOT NULL CHECK (octet_length(content) = size),
    shared bool NOT NULL,
    -- No foreign key: the document outlives the account that added it.
    uploaded_by uuid NOT NULL,
    created_at timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX documents_employee ON documents (employee_id);
