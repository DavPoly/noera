//! Descriptions of the tools that change and list nodes.

/// Description of `update_node`.
pub const UPDATE_NODE_DESCRIPTION: &str = "Change the title, the body or both of a saved node. \
Read the node with `get_node` first. Input: `id`, `expected_revision` (the revision you read) \
and at least one of `title` (1 to 200 characters, not blank) and `body` (0 to 2000 \
characters); a value you give replaces the old one whole, and one you leave out stays. \
Returns `id`, `type`, `title` and the new `revision`. The old version is kept and can be read \
with `get_history` or brought back with `revert_node`. Saving can take about ten seconds. \
Fails without saving anything when the node is at another revision (read it again), is \
deleted (use `restore_node` first) or does not exist, a limit is broken, the text has too \
many tokens for the model, the embedding model fails or the database is unreachable. \
Example: {\"id\": \"3f2b8c1e-5d4a-4b7e-9c1f-0a2b3c4d5e6f\", \"expected_revision\": 1, \
\"body\": \"The boiler was serviced in April.\"}";

/// Description of `delete_node`.
pub const DELETE_NODE_DESCRIPTION: &str = "Delete a node, only when the user asks for it. \
Nothing is erased: the node leaves search and can be brought back with `restore_node`. \
Input: `id` and `expected_revision` (the revision you read). Returns `id`, `type`, `title` \
and the new `revision`. Fails without changing anything when the node is at another revision \
(read it again with `get_node`), is already deleted or does not exist, or the database is \
unreachable. \
Example: {\"id\": \"3f2b8c1e-5d4a-4b7e-9c1f-0a2b3c4d5e6f\", \"expected_revision\": 2}";

/// Description of `restore_node`.
pub const RESTORE_NODE_DESCRIPTION: &str = "Bring back a deleted node, so search finds it \
again. Find deleted nodes with `list_nodes` and `deleted` set to true. Input: `id` and \
`expected_revision` (its current revision). Returns `id`, `type`, `title` and the new \
`revision`. Fails without changing anything when the node is at another revision, is not \
deleted or does not exist, or the database is unreachable. \
Example: {\"id\": \"3f2b8c1e-5d4a-4b7e-9c1f-0a2b3c4d5e6f\", \"expected_revision\": 3}";

/// Description of `revert_node`.
pub const REVERT_NODE_DESCRIPTION: &str = "Bring back the title and body a node had at an \
earlier revision, saved as a new revision; no version is lost. Look up the revision with \
`get_history`. Input: `id`, `revision` (the earlier one to bring back) and \
`expected_revision` (the current one). Returns `id`, `type`, `title` and the new `revision`. \
Saving can take about ten seconds. Fails without saving anything when the node is at another \
revision than expected, is deleted (use `restore_node` first) or does not exist, has no such \
earlier revision, the embedding model fails or the database is unreachable. \
Example: {\"id\": \"3f2b8c1e-5d4a-4b7e-9c1f-0a2b3c4d5e6f\", \"revision\": 1, \
\"expected_revision\": 3}";

/// Description of `get_history`.
pub const GET_HISTORY_DESCRIPTION: &str = "See the earlier versions of a node, deleted or \
not. Input: `id` and optionally `revision`, to also read the body of that version. Returns \
`current_revision` and `versions`, newest first, at most 100, the current one included, each \
with `revision`, `title`, `updated_at` (RFC 3339, UTC) and `deleted`. With `revision` it also \
returns `version`, the same fields and `body`; otherwise `version` is null. Changes nothing. \
Fails when the node or the revision does not exist, or the database is unreachable. \
Example: {\"id\": \"3f2b8c1e-5d4a-4b7e-9c1f-0a2b3c4d5e6f\", \"revision\": 1}";

/// Description of `list_nodes`.
pub const LIST_NODES_DESCRIPTION: &str = "List saved nodes, the latest change first, without \
their bodies. Use `search` to find nodes by meaning; use this to browse them or to find \
deleted ones. Input, all optional: `type` (only nodes of that type), `deleted` (default \
false; true lists only deleted nodes), `limit` (1 to 100, default 20) and `offset` (number \
of nodes to skip, default 0). Returns `nodes`, each with `id`, `type`, `title`, `revision`, \
`updated_at` and `deleted_at` (null for a live node); times are RFC 3339 in UTC. Also returns \
`total`, the number of nodes that match `type` and `deleted` over all pages, and \
`next_offset`, the `offset` of the next page, null on the last page. Changes nothing. Fails when a limit is broken, the type \
is unknown or the database is unreachable. \
Example: {\"deleted\": true, \"limit\": 10}";

#[cfg(test)]
mod tests {
    use super::*;
    use crate::graph::node_constants::{
        DEFAULT_LIST_LIMIT, MAX_BODY_CHARS, MAX_LIST_LIMIT, MAX_TITLE_CHARS,
    };
    use crate::graph::versioning::version_constants::MAX_HISTORY_VERSIONS;

    #[test]
    fn descriptions_state_the_limits_and_defaults_in_force() {
        for (description, claim) in [
            (
                UPDATE_NODE_DESCRIPTION,
                format!("1 to {MAX_TITLE_CHARS} characters"),
            ),
            (
                UPDATE_NODE_DESCRIPTION,
                format!("0 to {MAX_BODY_CHARS} characters"),
            ),
            (
                GET_HISTORY_DESCRIPTION,
                format!("at most {MAX_HISTORY_VERSIONS}"),
            ),
            (
                LIST_NODES_DESCRIPTION,
                format!("1 to {MAX_LIST_LIMIT}, default {DEFAULT_LIST_LIMIT}"),
            ),
        ] {
            assert!(description.contains(&claim), "missing: {claim}");
        }
    }
}
