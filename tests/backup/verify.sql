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
    IF (SELECT likes || '|' || dislikes FROM wishlists WHERE title = 'Backup test wishlist')
       <> 'Practical gifts|Salted caramel' THEN
        RAISE EXCEPTION 'wishlist gift preferences were not restored';
    END IF;
    IF (SELECT count(*) FROM wishlist_access_sessions) <> 1 THEN
        RAISE EXCEPTION 'backup test access session was not restored';
    END IF;
    IF (SELECT count(*) FROM wishlist_items WHERE name = 'Backup test gift') <> 1 THEN
        RAISE EXCEPTION 'backup test item was not restored';
    END IF;
    IF (SELECT image_key FROM wishlist_items WHERE name = 'Backup test gift')
       <> '00000000-0000-4000-8000-000000000099.png' THEN
        RAISE EXCEPTION 'item photo reference was not restored';
    END IF;
    IF (SELECT count(*) FROM claim_vaults) <> 1 THEN
        RAISE EXCEPTION 'backup test claim vault was not restored';
    END IF;
    IF (SELECT count(*) FROM claims) <> 1 THEN
        RAISE EXCEPTION 'backup test claim was not restored';
    END IF;
END
$$;
