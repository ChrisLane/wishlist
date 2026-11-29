CREATE TABLE claim_vaults (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    token_hash BYTEA NOT NULL UNIQUE,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

ALTER TABLE claims ADD COLUMN vault_id UUID REFERENCES claim_vaults(id) ON DELETE SET NULL;
CREATE INDEX claims_vault_id_idx ON claims(vault_id);
