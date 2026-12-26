//! Descriptions of the node type tools.

/// Description of `define_type`.
pub const DEFINE_TYPE_DESCRIPTION: &str = "Add a category (node type), so that notes can be \
saved under it with `create_node`. Use it only when the user wants a new category, and check \
`list_types_and_relations` first for one that fits. Input: `name` (1 to 50 characters: a-z, 0-9 \
and underscore, starting with a letter) and `description` (what belongs in it; 1 to 500 \
characters after trimming, not blank). Returns `name` and `description`. A type cannot be \
changed or removed. Fails without changing anything when the name is already defined, a \
rule is broken or the database is unreachable. \
Example: {\"name\": \"recipe\", \"description\": \"Dishes the user cooks\"}";

/// Description of `list_types_and_relations`.
pub const LIST_TYPES_AND_RELATIONS_DESCRIPTION: &str = "List every category (node type) a node \
can have, ordered by name, and every relationship name ever used to connect nodes. Takes no \
input. Returns `types`, each with `name` and `description`, and `relations`, the names for \
`connect`. Changes nothing. Fails when the database is unreachable. Example: {}";

#[cfg(test)]
mod tests {
    use super::*;
    use crate::common::constants::MAX_NAME_CHARS;
    use crate::graph::node_types::type_constants::MAX_TYPE_DESCRIPTION_CHARS;

    #[test]
    fn description_states_the_limits_in_force() {
        for claim in [
            format!("1 to {MAX_NAME_CHARS} characters"),
            format!("1 to {MAX_TYPE_DESCRIPTION_CHARS} characters"),
        ] {
            assert!(DEFINE_TYPE_DESCRIPTION.contains(&claim), "missing: {claim}");
        }
    }
}
