-- Named, directed connections between nodes. A disconnected one is kept.
CREATE TABLE edge_types (
    name text PRIMARY KEY
);

CREATE TABLE edges (
    id         uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    source_id  uuid NOT NULL REFERENCES nodes (id),
    target_id  uuid NOT NULL REFERENCES nodes (id),
    relation   text NOT NULL REFERENCES edge_types (name),
    note       text,
    created_at timestamptz NOT NULL DEFAULT now(),
    deleted_at timestamptz,
    CHECK (source_id <> target_id)
);

CREATE UNIQUE INDEX edges_connected ON edges (source_id, relation, target_id)
    WHERE deleted_at IS NULL;
