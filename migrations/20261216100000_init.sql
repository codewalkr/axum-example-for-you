CREATE TABLE blogpost (
    id           BLOB PRIMARY KEY NOT NULL,
    title        TEXT NOT NULL,
    content      TEXT NOT NULL,
    cover_image  TEXT NOT NULL,
    published    BOOLEAN NOT NULL DEFAULT FALSE,
    created_date TEXT NOT NULL
);
