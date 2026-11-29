CREATE TABLE wishlist_access_sessions (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    wishlist_id UUID NOT NULL REFERENCES wishlists(id) ON DELETE CASCADE,
    token_hash BYTEA NOT NULL UNIQUE,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    expires_at TIMESTAMPTZ NOT NULL,
    CONSTRAINT wishlist_access_expiry CHECK (expires_at > created_at)
);
CREATE INDEX wishlist_access_sessions_expiry_idx ON wishlist_access_sessions(expires_at);
