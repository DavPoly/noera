-- The versions a node had before its current one. Rows are only ever added.
CREATE TABLE node_versions (
    node_id    uuid NOT NULL REFERENCES nodes (id),
    revision   integer NOT NULL,
    title      text NOT NULL,
    body       text NOT NULL,
    updated_at timestamptz NOT NULL,
    deleted_at timestamptz,
    PRIMARY KEY (node_id, revision)
);
