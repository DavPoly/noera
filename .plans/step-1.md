# Step 1: knowledge graph with hybrid search

- Status: in-progress (pull request 2; pull request 1 is merged)
- BASE (pull request 1): dab43eb23e701d481feaf590d7daef33a0de88f5
- BASE (pull request 2): e55114d57f99bd7055a27381447918e6e91de38f
- Pull request branches: feat/project-setup, feat/note-search,
  feat/mcp-server, feat/safe-edits, feat/knowledge-graph,
  feat/hybrid-search, feat/profile, feat/search-context-and-guide
- Subagent branches: feat/skeleton, chore/checks, feat/versioned-nodes,
  feat/chunking

## Goal

A personal knowledge graph with hybrid retrieval (vector and word search),
written in Rust, served to any MCP client (stdio), stored in Postgres with
pgvector.

## Acceptance criteria

- Save, read, update, delete and restore notes, links, to-dos, skills and
  profile entries. Deletes are recoverable and every change is versioned.
- Any node can be connected to any node with a named, directed edge.
- Search finds passages by meaning and by words, in several languages, with
  sources and connected nodes.
- Profile categories can be added without a code change.
- Nothing listens on the network. Content never appears in logs.
- Format (100 columns), lint, tests and a secret scan pass in CI.

Out of scope: login, hosting, meetings and their import, bulk import, sync.

## Pull requests

| PR | Tasks | Delivers |
| -- | ----- | -------- |
| 1a | T1, T2 | project setup, local database, checks |
| 1b | T1 | tables, search model, save and find in tests |
| 1c | T1 | MCP tools and commands |
| 2 | T3 versioned nodes, T4 chunking (parallel) | edits, history, passages |
| 3 | T5 graph edges | types, connect, walk |
| 4 | T6 hybrid search | vector and word ranking, question set |
| 5 | T7 profile, T8 skills | profile categories, to-dos, links, skills |
| 6 | T9 search context, T10 readme | connected results, setup guide |

Each pull request starts only after its brief is approved.

## Execution (mandatory)

Every task is implemented by an `implement` subagent in its own worktree
under `.claude/temp_worktree/`, merged with `--no-ff`. Each batch is launched
in one call. The main session does not implement tasks. Before each pull
request, `reviewer` and `quality` subagents review `BASE..HEAD`, with at
most two fix rounds.

## Pull request 1: interfaces

Commands: `noera` serves MCP over stdio. `noera setup` runs migrations and
downloads the model. Configuration from environment: `DATABASE_URL`
(required).

Schema (`migrations/`):

- `node_types(name pk, description)`, seeded with `note`
- `nodes(id uuid pk, node_type fk, title, body, revision, created_at,
  updated_at, deleted_at)`
- `chunks(id uuid pk, node_id fk, ordinal, content, embedding vector(768),
  model)`, unique `(node_id, ordinal)`, exact cosine search (no index)

Tools:

- `create_node {type = "note", title, body}` returns id, type, title, revision
- `get_node {id}` returns the whole node
- `search {query, limit = 5, max 20}` returns node_id, type, title, passage,
  score (cosine similarity)

Limits: title 1 to 200 characters, body up to 2000 (until passages are
split), query 1 to 2000, at most 2400 tokens per embedded text.

Embedder: an interface with `model_name`, `embed_document(title, body)` and
`embed_query(query)`. Real implementation: EmbeddingGemma 2 through
`fastembed` (prompts `Document` and `SearchQuery`, 768 dimensions). Tests use
a deterministic stand-in. A node is saved only if its embedding succeeds.

Files: T1 owns `Cargo.*`, `rust-toolchain.toml`, `rustfmt.toml`,
`.gitignore`, `compose.yaml`, `migrations/`, `src/`, `tests/`. T2 owns
`.github/`, `.githooks/`, `.gitleaks.toml`.

Gate: measure model load time, peak memory and time per embedding before
building on it. Stop and ask if memory is above 2.5 GB, loading takes over
20 seconds or a short note takes over 2 seconds to embed.

Verification: `cargo fmt --check`, `cargo clippy --all-targets -- -D
warnings`, `cargo test` against Postgres, and one ignored test that runs the
real model.

## Pull request 2: interfaces (approved)

T3 and T4 ran in parallel on `feat/safe-edits`. The result was too large to
review in one pull request, so it ships in six, merged in order, each about
500 changed lines:

| Part | Branch | Delivers |
| -- | -- | -- |
| 2a | feat/update-service | edit a note and keep the old version (code and tests) |
| 2b | feat/update-tool | `update_node` |
| 2c | feat/note-history | `get_history`, `revert_node` |
| 2d | feat/note-delete | `delete_node`, `restore_node` |
| 2e | feat/list-notes | `list_nodes` |
| 2f | feat/passage-splitter | the passage splitter |

Later pull requests are kept to about 500 changed lines too.

### T3: versioned nodes

Migration `0002`: `node_versions(node_id fk, revision, title, body,
updated_at, deleted_at)`, primary key `(node_id, revision)`. It holds the
versions a node had before. `0001` is not edited. `build.rs` rebuilds the
program when `migrations/` changes.

Every change copies the current row into `node_versions`, then raises
`revision` and sets `updated_at`, in one transaction. A change names
`expected_revision` and is refused when the node is at another one, also when
it changed while the text was being embedded. Nothing is saved when the
embedding fails or the client cancels. Nothing is ever erased.

Tools:

- `update_node {id, expected_revision, title?, body?}`: at least one of
  `title` and `body`; not for a deleted node; replaces the node's passages.
  Returns id, type, title, revision
- `delete_node {id, expected_revision}`: sets `deleted_at`, keeps passages.
  Refused when already deleted. Same return
- `restore_node {id, expected_revision}`: refused when not deleted. Same
  return
- `revert_node {id, revision, expected_revision}`: title and body of an
  earlier revision become a new one; not for a deleted node. Same return
- `get_history {id, revision?}`: returns `current_revision` and `versions`
  (revision, title, updated_at, deleted), newest first, at most 100, the
  current one included. With `revision`, also `version` with that body
- `list_nodes {type?, deleted = false}`: `deleted = true` lists only deleted
  nodes. Newest change first, at most 500, no paging. Returns `nodes` (id,
  type, title, revision, updated_at, deleted_at) and `total`, the count of all
  matches

`update_node`, `delete_node` and `revert_node` are marked destructive. Logs
hold ids, never content. Server instructions and tool descriptions are
updated.

### T4: passage splitter (not connected yet)

`retrieval::chunking`: `split_markdown(body, max_chars) -> Vec<Passage>`,
`Passage { heading_path: Vec<String>, content: String }`, using
`pulldown-cmark`. A passage starts at each heading; `content` is source text,
heading line included; `heading_path` is the enclosing headings and its own.
A longer section is cut by `text-splitter`'s `MarkdownSplitter`, at the
largest Markdown or Unicode boundaries that fit. `max_chars` limits the
text; a passage may be longer by its leading indentation. No passage is
blank, and no non-whitespace text is lost or repeated.

Files: T4 owns `Cargo.toml`, `Cargo.lock`, `src/retrieval/mod.rs` and
`src/retrieval/chunking/`. T3 owns `build.rs`, `migrations/`, the rest of
`src/` and `tests/`.

## Pull request 3: interfaces

Part 3a: categories that notes can be saved under. No new migration. It ships
as two pull requests, merged in order: `feat/type-storage` (storage and rules),
then `feat/type-tools` (`define_type` and `list_types`).

- `define_type {name, description}` returns name and description. `name` is
  lowercase snake_case starting with a letter, 1 to 50 characters;
  `description` is 1 to 500 characters after trimming. An existing name is
  refused.
- `list_types_and_relations {}` returns `types` (name, description),
  ordered by name.
- An unknown type in `create_node` or `list_nodes` names
  `list_types_and_relations`.

Part 3b: named, directed connections between notes, in three pull requests, merged in
order: `feat/connect-storage` (migration `0003`, `connect`, relation names),
`feat/disconnect-storage` (`disconnect`, revival), then `feat/connect-tools`.

- `connect {from, to, relation, note?}` and `disconnect {from, to, relation}`;
  `list_types_and_relations` also returns the relation names.
- Reconnecting without a note revives the old row; with a note it adds a row.

Part 3c: what a note is connected to, in one pull request, `feat/neighbors`. No new
migration.

- `neighbors {id, depth = 1 (1 to 3), relation?}` follows live connections in both
  directions, at every step only those of `relation` when given. Deleted nodes are not
  returned or walked through; a deleted start is refused.
- Returns `neighbors` (id, type, title, distance, connection: from, to, relation, note),
  each node once at its shortest distance, nearest first, then by title and id, at most
  100, and `total`, the count of all matches.
- Known limit: each call reads the whole edge table.

## Decisions log

- Commit author is the GitHub no-reply address.
- Body limit cut from 20000 to 2000: a long note used 5.2 GB and 67 s.
- HNSW index removed: filtering after it could return no results.
- Model cache defaults to `~/.cache/noera`.
- Pull request 1 split in three, merged in order; 1b and 1c open after
  the one before is merged.
- A repeated delete says the node is already deleted and does not suggest
  restoring it.
- YAML front matter is read as metadata only at the start of a note.
- `list_nodes` refuses an unknown type; `revert_node` accepts only an earlier
  revision.
- Pull requests after pull request 2 are kept to about 400 changed lines.

## Later

- Filters for listing notes (for example by date or text). Not needed now.
