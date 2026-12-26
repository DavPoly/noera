//! Descriptions of the connection tools.

/// Description of `connect`.
pub const CONNECT_DESCRIPTION: &str = "Connect two nodes with a named relationship that \
points from one to the other. Use it when the user says how two saved things relate. Input: \
`from` and `to` (ids of two different nodes), `relation` (1 to 50 characters: a-z, 0-9 and \
underscore, starting with a letter; a new name is created, so check `list_types_and_relations` \
first for one that fits) and optionally `note` (why they are connected; 1 to 500 characters after \
trimming). Returns `from`, `to`, `relation` and `note` (or null). Connecting again after \
`disconnect` without a `note` brings the old note back. Fails without changing anything \
when a node is missing or deleted, the nodes are already connected this way, a rule is \
broken or the database is unreachable. \
Example: {\"from\": \"3f2b8c1e-5d4a-4b7e-9c1f-0a2b3c4d5e6f\", \
\"to\": \"9a1c7d2b-0e3f-4a5b-8c6d-1f2e3a4b5c6d\", \"relation\": \"depends_on\"}";

/// Description of `disconnect`.
pub const DISCONNECT_DESCRIPTION: &str = "Disconnect two nodes. Use it only when the user \
asks. Input: `from`, `to` and `relation`, as given to `connect`; the direction matters. \
Returns the same three. Works when a node is deleted. The connection and its note are kept: \
while both nodes are live, `connect` without a `note` brings them back. Fails without changing \
anything when an id is not a UUID, `from` and `to` are the same node, `relation` breaks the \
rule of `connect`, the nodes are not connected this way or the database is unreachable. \
Example: {\"from\": \"3f2b8c1e-5d4a-4b7e-9c1f-0a2b3c4d5e6f\", \
\"to\": \"9a1c7d2b-0e3f-4a5b-8c6d-1f2e3a4b5c6d\", \"relation\": \"depends_on\"}";

/// Description of `neighbors`.
pub const NEIGHBORS_DESCRIPTION: &str = "List the notes connected to a note, following \
connections in both directions up to `depth` steps (1 to 3, default 1), optionally only those \
of one `relation`. Returns at most 100 `neighbors` and the `total`; each has the `connection` \
that reached it. Deleted notes are skipped.";

#[cfg(test)]
mod tests {
    use super::*;
    use crate::common::constants::MAX_NAME_CHARS;
    use crate::graph::edges::edge_constants::{
        DEFAULT_DEPTH, MAX_DEPTH, MAX_NEIGHBORS, MAX_NOTE_CHARS,
    };

    #[test]
    fn description_states_the_limits_in_force() {
        for claim in [
            format!("1 to {MAX_NAME_CHARS} characters"),
            format!("1 to {MAX_NOTE_CHARS} characters"),
        ] {
            assert!(CONNECT_DESCRIPTION.contains(&claim), "missing: {claim}");
        }
    }

    #[test]
    fn neighbors_description_states_the_limits_in_force() {
        for claim in [
            format!("1 to {MAX_DEPTH}, default {DEFAULT_DEPTH}"),
            format!("at most {MAX_NEIGHBORS}"),
        ] {
            assert!(NEIGHBORS_DESCRIPTION.contains(&claim), "missing: {claim}");
        }
    }
}
