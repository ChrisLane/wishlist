ALTER TABLE wishlist_items ADD COLUMN image_key TEXT;

ALTER TABLE wishlist_items
    ADD CONSTRAINT wishlist_items_image_key_format
    CHECK (image_key IS NULL OR image_key ~ '^[0-9a-f-]{36}\.(jpg|png|webp)$');
