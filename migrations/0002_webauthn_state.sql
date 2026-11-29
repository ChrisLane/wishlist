-- Ceremony state is security-sensitive and must remain server-side, single use,
-- and short lived. It is serialized only in this database column.
ALTER TABLE webauthn_challenges ADD COLUMN state_data BYTEA;
ALTER TABLE users ADD COLUMN account_name TEXT UNIQUE;
UPDATE users SET account_name = 'user-' || left(id::text, 8);
ALTER TABLE users ALTER COLUMN account_name SET NOT NULL;
ALTER TABLE users ADD CONSTRAINT users_account_name_length CHECK (char_length(account_name) BETWEEN 3 AND 32);
