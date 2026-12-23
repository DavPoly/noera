CREATE EXTENSION IF NOT EXISTS vector;

CREATE TABLE node_types (
    name        text PRIMARY KEY,
    description text NOT NULL
);

INSERT INTO node_types (name, description)
VALUES ('note', 'Free-form text worth keeping');

CREATE TABLE nodes (
    id         uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    node_type  text NOT NULL REFERENCES node_types (name),
    title      text NOT NULL,
    body       text NOT NULL,
    revision   integer NOT NULL DEFAULT 1,
    created_at timestamptz NOT NULL DEFAULT now(),
    updated_at timestamptz NOT NULL DEFAULT now(),
    deleted_at timestamptz
);

CREATE TABLE chunks (
    id        uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    node_id   uuid NOT NULL REFERENCES nodes (id) ON DELETE CASCADE,
    ordinal   integer NOT NULL,
    content   text NOT NULL,
    embedding vector(768) NOT NULL,
    model     text NOT NULL,
    UNIQUE (node_id, ordinal)
);
