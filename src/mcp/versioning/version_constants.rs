//! Descriptions of the tools that change nodes.

/// Description of `update_node`.
pub const UPDATE_NODE_DESCRIPTION: &str = "Change the title, the body or both of a saved node. \
Read the node with `get_node` first. Input: `id`, `expected_revision` (the revision you read) \
and at least one of `title` (1 to 200 characters, not blank) and `body` (0 to 2000 \
characters); a value you give replaces the old one whole, and one you leave out stays. \
Returns `id`, `type`, `title` and the new `revision`. The old version is kept. Saving can take about ten seconds. \
Fails without saving anything when the node is at another revision (read it again) or \
does not exist, a limit is broken, the text has too \
many tokens for the model, the embedding model fails or the database is unreachable. \
Example: {\"id\": \"3f2b8c1e-5d4a-4b7e-9c1f-0a2b3c4d5e6f\", \"expected_revision\": 1, \
\"body\": \"The boiler was serviced in April.\"}";

#[cfg(test)]
mod tests {
    use super::*;
    use crate::graph::node_constants::{MAX_BODY_CHARS, MAX_TITLE_CHARS};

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
        ] {
            assert!(description.contains(&claim), "missing: {claim}");
        }
    }
}
