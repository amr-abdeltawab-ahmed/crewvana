-- A certificate can name the request it is for: one of the same person's.
ALTER TABLE leave_requests ADD CONSTRAINT leave_requests_owner UNIQUE (id, employee_id);
ALTER TABLE documents
    ADD COLUMN leave_request_id uuid,
    ADD CONSTRAINT documents_leave_request_fkey FOREIGN KEY (leave_request_id, employee_id)
        REFERENCES leave_requests (id, employee_id);
