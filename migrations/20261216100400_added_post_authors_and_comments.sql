ALTER TABLE blogpost ADD COLUMN blogpost_author_id BLOB REFERENCES user (id);

CREATE TABLE comment (
    id                BLOB PRIMARY KEY NOT NULL,
    comment           TEXT NOT NULL,
    approved          BOOLEAN NOT NULL DEFAULT FALSE,
    created_date      TEXT NOT NULL,
    blogpost_id       BLOB NOT NULL REFERENCES blogpost (id) ON DELETE CASCADE,
    comment_author_id BLOB REFERENCES user (id)
);

CREATE INDEX ix_comment_blogpost_id ON comment (blogpost_id);
