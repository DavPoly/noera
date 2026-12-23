# Step 1: knowledge graph with hybrid search

- Status: in-progress (pull request 1, split into 1a, 1b, 1c)
- BASE (pull request 1): dab43eb23e701d481feaf590d7daef33a0de88f5
- Pull request branches: feat/project-setup, feat/note-search,
  feat/claude-connection, feat/safe-edits, feat/knowledge-graph,
  feat/hybrid-search, feat/profile, feat/search-context-and-guide
- Subagent branches: feat/skeleton, chore/checks

## Goal

A personal knowledge graph with hybrid retrieval (vector and word search),
written in Rust, served to Claude over MCP (stdio), stored in Postgres with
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

## Decisions log

- Commit author is the GitHub no-reply address.
- Body limit cut from 20000 to 2000: a long note used 5.2 GB and 67 s.
- HNSW index removed: filtering after it could return no results.
- Model cache defaults to `~/.cache/noera`.
- Pull request 1 split in three, merged in order; 1b and 1c open after
  the one before is merged.
