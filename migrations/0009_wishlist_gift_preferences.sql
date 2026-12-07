ALTER TABLE wishlists
    ADD COLUMN likes TEXT NOT NULL DEFAULT '',
    ADD COLUMN dislikes TEXT NOT NULL DEFAULT '';

ALTER TABLE wishlists
    ADD CONSTRAINT wishlists_likes_length CHECK (char_length(likes) <= 200),
    ADD CONSTRAINT wishlists_dislikes_length CHECK (char_length(dislikes) <= 200);
