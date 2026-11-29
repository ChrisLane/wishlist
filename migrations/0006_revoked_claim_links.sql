CREATE TABLE revoked_claim_links (
    token_hash BYTEA PRIMARY KEY,
    public_id BYTEA NOT NULL,
    revoked_at TIMESTAMPTZ NOT NULL DEFAULT now()
);
