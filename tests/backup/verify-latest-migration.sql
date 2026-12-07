DO $$
BEGIN
    IF (SELECT count(*) FROM users WHERE display_name = 'Backup Test User') <> 1 THEN
        RAISE EXCEPTION 'backup test user was not restored';
    END IF;
    IF (SELECT count(*) FROM passkeys WHERE name = 'Backup test passkey') <> 1 THEN
        RAISE EXCEPTION 'backup test passkey was not restored';
    END IF;
    IF (SELECT count(*) FROM recovery_codes) <> 1 THEN
        RAISE EXCEPTION 'backup test recovery code was not restored';
    END IF;
    IF (SELECT count(*) FROM sessions) <> 1 THEN
        RAISE EXCEPTION 'backup test session was not restored';
    END IF;
    IF (SELECT count(*) FROM webauthn_challenges) <> 1 THEN
        RAISE EXCEPTION 'backup test challenge was not restored';
    END IF;
    IF (SELECT count(*) FROM wishlists WHERE title = 'Backup test wishlist') <> 1 THEN
        RAISE EXCEPTION 'backup test wishlist was not restored';
    END IF;
    IF (SELECT count(*) FROM wishlist_access_sessions) <> 1 THEN
        RAISE EXCEPTION 'backup test access session was not restored';
    END IF;
    IF (SELECT count(*) FROM wishlist_items WHERE name = 'Backup test gift') <> 1 THEN
        RAISE EXCEPTION 'backup test item was not restored';
    END IF;
    IF (SELECT count(*) FROM claims) <> 1 THEN
        RAISE EXCEPTION 'backup test claim was not preserved by the forward migration';
    END IF;
    IF NOT EXISTS (SELECT 1 FROM information_schema.columns
                   WHERE table_name = 'claims' AND column_name = 'vault_id') THEN
        RAISE EXCEPTION 'latest schema migration was not applied';
    END IF;
    IF to_regclass('public.claim_vaults') IS NULL THEN
        RAISE EXCEPTION 'latest migration did not recreate the claim vault table';
    END IF;
END
$$;
