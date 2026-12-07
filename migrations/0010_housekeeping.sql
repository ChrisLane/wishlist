ALTER TABLE registration_invites
    ADD COLUMN used_by UUID REFERENCES users(id) ON DELETE SET NULL;

CREATE INDEX registration_invites_created_by_idx ON registration_invites(created_by);
CREATE INDEX registration_invites_used_by_idx ON registration_invites(used_by);
CREATE INDEX webauthn_challenges_user_idx ON webauthn_challenges(user_id);
CREATE INDEX wishlist_access_sessions_wishlist_idx ON wishlist_access_sessions(wishlist_id);
CREATE INDEX revoked_claim_links_revoked_at_idx ON revoked_claim_links(revoked_at);
