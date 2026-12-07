INSERT INTO users (id, webauthn_user_handle, account_name, display_name)
VALUES (
    '00000000-0000-4000-8000-000000000001',
    decode('000102030405060708090a0b0c0d0e0f', 'hex'),
    'backup-test-user',
    'Backup Test User'
);

INSERT INTO passkeys (id, user_id, credential_id, public_key, name)
VALUES (
    '00000000-0000-4000-8000-000000000002',
    '00000000-0000-4000-8000-000000000001',
    decode('10', 'hex'),
    decode('20', 'hex'),
    'Backup test passkey'
);

INSERT INTO recovery_codes (id, user_id, code_hash)
VALUES (
    '00000000-0000-4000-8000-000000000003',
    '00000000-0000-4000-8000-000000000001',
    decode(repeat('30', 32), 'hex')
);

INSERT INTO sessions (id, user_id, token_hash, csrf_secret, expires_at)
VALUES (
    '00000000-0000-4000-8000-000000000004',
    '00000000-0000-4000-8000-000000000001',
    decode(repeat('40', 32), 'hex'),
    decode(repeat('41', 32), 'hex'),
    now() + interval '1 day'
);

INSERT INTO webauthn_challenges (id, user_id, purpose, challenge, expires_at)
VALUES (
    '00000000-0000-4000-8000-000000000005',
    '00000000-0000-4000-8000-000000000001',
    'registration',
    decode(repeat('50', 32), 'hex'),
    now() + interval '5 minutes'
);

INSERT INTO wishlists (id, owner_id, public_id, title, likes, dislikes)
VALUES (
    '00000000-0000-4000-8000-000000000006',
    '00000000-0000-4000-8000-000000000001',
    decode(repeat('60', 32), 'hex'),
    'Backup test wishlist',
    'Practical gifts',
    'Salted caramel'
);

INSERT INTO wishlist_access_sessions (id, wishlist_id, token_hash, expires_at)
VALUES (
    '00000000-0000-4000-8000-000000000007',
    '00000000-0000-4000-8000-000000000006',
    decode(repeat('70', 32), 'hex'),
    now() + interval '1 day'
);

INSERT INTO wishlist_items (id, wishlist_id, name)
VALUES (
    '00000000-0000-4000-8000-000000000008',
    '00000000-0000-4000-8000-000000000006',
    'Backup test gift'
);

INSERT INTO claim_vaults (id, token_hash)
VALUES (
    '00000000-0000-4000-8000-000000000009',
    decode(repeat('90', 32), 'hex')
);

INSERT INTO claims (id, item_id, quantity, token_hash, vault_id)
VALUES (
    '00000000-0000-4000-8000-00000000000a',
    '00000000-0000-4000-8000-000000000008',
    1,
    decode(repeat('a0', 32), 'hex'),
    '00000000-0000-4000-8000-000000000009'
);
