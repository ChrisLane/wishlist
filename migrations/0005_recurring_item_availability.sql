ALTER TABLE wishlist_items
    ADD COLUMN renewal_months INTEGER;

ALTER TABLE wishlist_items
    ADD CONSTRAINT wishlist_items_renewal_months_supported
    CHECK (renewal_months IS NULL OR renewal_months IN (6, 12));

COMMENT ON COLUMN wishlist_items.renewal_months IS
    'NULL means claims never renew; supported rolling renewal periods are 6 or 12 months.';
