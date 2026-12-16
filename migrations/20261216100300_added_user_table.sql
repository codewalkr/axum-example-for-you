CREATE TABLE user (
    id              BLOB PRIMARY KEY NOT NULL,
    first_name      TEXT NOT NULL,
    last_name       TEXT NOT NULL,
    email           TEXT NOT NULL UNIQUE,
    username        TEXT NOT NULL UNIQUE,
    profile_image   TEXT NOT NULL,
    is_superuser    BOOLEAN NOT NULL DEFAULT FALSE,
    is_active       BOOLEAN NOT NULL DEFAULT TRUE,
    is_author       BOOLEAN NOT NULL DEFAULT FALSE,
    is_member       BOOLEAN NOT NULL DEFAULT FALSE,
    hashed_password TEXT NOT NULL,
    created_date    TEXT NOT NULL
);
