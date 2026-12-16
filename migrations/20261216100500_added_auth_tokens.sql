-- Single-use tokens for email verification and password reset links
CREATE TABLE auth_token (
    id         BLOB PRIMARY KEY NOT NULL,
    token_hash TEXT NOT NULL UNIQUE,
    purpose    TEXT NOT NULL,
    user_id    BLOB NOT NULL REFERENCES user (id) ON DELETE CASCADE,
    expires    TEXT NOT NULL
);
