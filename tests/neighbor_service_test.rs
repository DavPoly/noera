//! Walking connections against a real Postgres.

// A failed expectation is how a test fails.
#![allow(clippy::unwrap_used)]

use noera::common::errors::Error;
use noera::graph::edges::edge_constants::{MAX_DEPTH, MAX_NEIGHBORS};
use noera::graph::edges::edge_model::{Neighbor, NeighborRequest, Neighborhood};
use noera::graph::edges::edge_service::EdgeService;
use sqlx::PgPool;
use uuid::Uuid;

/// Saves one note per title.
async fn notes(pool: &PgPool, titles: &[&str]) {
    sqlx::query(
        "INSERT INTO nodes (node_type, title, body) SELECT 'note', title, '' FROM unnest($1) title",
    )
    .bind(titles)
    .execute(pool)
    .await
    .unwrap();
}

async fn id(pool: &PgPool, title: &str) -> Uuid {
    sqlx::query_scalar("SELECT id FROM nodes WHERE title = $1")
        .bind(title)
        .fetch_one(pool)
        .await
        .unwrap()
}

/// Gives the notes ids that ascend in the order of the titles, before they are linked.
async fn number(pool: &PgPool, titles: &[&str]) {
    for (number, title) in (1_u128..).zip(titles) {
        sqlx::query("UPDATE nodes SET id = $1 WHERE title = $2")
            .bind(Uuid::from_u128(number))
            .bind(title)
            .execute(pool)
            .await
            .unwrap();
    }
}

async fn link(pool: &PgPool, from: &str, to: &str, relation: &str) {
    sqlx::query("INSERT INTO edge_types (name) VALUES ($1) ON CONFLICT DO NOTHING")
        .bind(relation)
        .execute(pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO edges (source_id, target_id, relation) VALUES ($1, $2, $3)")
        .bind(id(pool, from).await)
        .bind(id(pool, to).await)
        .bind(relation)
        .execute(pool)
        .await
        .unwrap();
}

/// Notes A to E in a row: A-B, C-B, C-D, D-E, with B-C by another relation.
async fn chain(pool: &PgPool) {
    notes(pool, &["A", "B", "C", "D", "E"]).await;
    for (from, to, relation) in [
        ("A", "B", "cites"),
        ("C", "B", "part_of"),
        ("C", "D", "cites"),
        ("D", "E", "cites"),
    ] {
        link(pool, from, to, relation).await;
    }
}

async fn walk(
    pool: &PgPool,
    start: &str,
    depth: u32,
    relation: Option<&str>,
) -> Result<Neighborhood, Error> {
    let relation: Option<String> = relation.map(str::to_owned);
    let request: NeighborRequest = NeighborRequest::new(id(pool, start).await, depth, relation)?;
    EdgeService::new(pool.clone()).neighbors(request).await
}

/// The title and distance of every neighbor, in the order returned.
async fn reached(
    pool: &PgPool,
    start: &str,
    depth: u32,
    relation: Option<&str>,
) -> Vec<(String, i32)> {
    let found: Neighborhood = walk(pool, start, depth, relation).await.unwrap();
    found
        .neighbors
        .into_iter()
        .map(|neighbor: Neighbor| -> (String, i32) { (neighbor.title, neighbor.distance) })
        .collect()
}

fn at(expected: &[(&str, i32)]) -> Vec<(String, i32)> {
    expected
        .iter()
        .map(|(title, distance): &(&str, i32)| -> (String, i32) {
            ((*title).to_owned(), *distance)
        })
        .collect()
}

#[sqlx::test(migrator = "noera::common::database::MIGRATOR")]
async fn connections_are_followed_both_ways_up_to_the_depth(pool: PgPool) {
    chain(&pool).await;

    let found: Vec<(String, i32)> = reached(&pool, "B", 2, None).await;

    assert_eq!(found, at(&[("A", 1), ("C", 1), ("D", 2)]));
}

#[sqlx::test(migrator = "noera::common::database::MIGRATOR")]
async fn cycle_lists_each_node_once_at_its_shortest_distance(pool: PgPool) {
    chain(&pool).await;
    link(&pool, "C", "A", "cites").await;

    let found: Vec<(String, i32)> = reached(&pool, "A", MAX_DEPTH, None).await;

    assert_eq!(found, at(&[("B", 1), ("C", 1), ("D", 2), ("E", 3)]));
}

#[sqlx::test(migrator = "noera::common::database::MIGRATOR")]
async fn relation_applies_to_every_step(pool: PgPool) {
    chain(&pool).await;

    let found: Vec<(String, i32)> = reached(&pool, "A", MAX_DEPTH, Some("cites")).await;

    assert_eq!(found, at(&[("B", 1)]));
}

#[sqlx::test(migrator = "noera::common::database::MIGRATOR")]
async fn deleted_node_is_not_walked_through(pool: PgPool) {
    chain(&pool).await;
    sqlx::query("UPDATE nodes SET deleted_at = now() WHERE title = 'C'")
        .execute(&pool)
        .await
        .unwrap();

    let found: Vec<(String, i32)> = reached(&pool, "A", MAX_DEPTH, None).await;
    let from_deleted: Result<Neighborhood, Error> = walk(&pool, "C", 1, None).await;

    assert_eq!(found, at(&[("B", 1)]));
    assert!(matches!(from_deleted, Err(Error::NodeDeleted)));
}

#[sqlx::test(migrator = "noera::common::database::MIGRATOR")]
async fn disconnected_connection_is_not_followed(pool: PgPool) {
    chain(&pool).await;
    sqlx::query("UPDATE edges SET deleted_at = now() WHERE relation = 'part_of'")
        .execute(&pool)
        .await
        .unwrap();

    let found: Vec<(String, i32)> = reached(&pool, "A", MAX_DEPTH, None).await;

    assert_eq!(found, at(&[("B", 1)]));
}

#[sqlx::test(migrator = "noera::common::database::MIGRATOR")]
async fn connection_given_is_the_stored_one_from_a_nearer_node(pool: PgPool) {
    notes(&pool, &["start", "left", "right", "far", "farthest"]).await;
    // Among the connections of a node, the one from the lowest id is picked, so every
    // node that is not nearer gets a lower id than the nearer one.
    number(&pool, &["farthest", "left", "right", "far", "start"]).await;
    for (from, to) in [
        ("left", "start"),
        ("start", "right"),
        ("left", "right"),
        ("right", "far"),
        ("farthest", "far"),
    ] {
        link(&pool, from, to, "cites").await;
    }

    let found: Neighborhood = walk(&pool, "start", MAX_DEPTH, None).await.unwrap();

    let given: Vec<(String, Uuid, Uuid)> = found
        .neighbors
        .into_iter()
        .map(|neighbor: Neighbor| -> (String, Uuid, Uuid) {
            (neighbor.title, neighbor.source_id, neighbor.target_id)
        })
        .collect();
    let mut expected: Vec<(String, Uuid, Uuid)> = Vec::new();
    for (title, from, to) in [
        ("left", "left", "start"),
        ("right", "start", "right"),
        ("far", "right", "far"),
        ("farthest", "farthest", "far"),
    ] {
        let ends: (Uuid, Uuid) = (id(&pool, from).await, id(&pool, to).await);
        expected.push((title.to_owned(), ends.0, ends.1));
    }
    assert_eq!(given, expected);
}

#[sqlx::test(migrator = "noera::common::database::MIGRATOR")]
async fn two_relations_between_a_pair_give_one_result(pool: PgPool) {
    notes(&pool, &["A", "B"]).await;
    link(&pool, "A", "B", "part_of").await;
    link(&pool, "A", "B", "cites").await;

    let found: Neighborhood = walk(&pool, "A", 1, None).await.unwrap();

    assert_eq!(found.total, 1);
    assert_eq!(found.neighbors.len(), 1);
    assert_eq!(found.neighbors[0].relation, "cites");
}

#[sqlx::test(migrator = "noera::common::database::MIGRATOR")]
async fn nearest_are_kept_and_all_are_counted_past_the_cap(pool: PgPool) {
    let leaves: Vec<String> = (0..=MAX_NEIGHBORS)
        .map(|number: u32| -> String { format!("leaf {number:03}") })
        .collect();
    let titles: Vec<&str> = leaves.iter().map(String::as_str).collect();
    notes(&pool, &titles).await;
    notes(&pool, &["start", "A far one"]).await;
    for leaf in &titles {
        link(&pool, "start", leaf, "cites").await;
    }
    link(&pool, titles[0], "A far one", "cites").await;

    let found: Neighborhood = walk(&pool, "start", 2, None).await.unwrap();

    assert_eq!(found.total, i64::from(MAX_NEIGHBORS) + 2);
    assert_eq!(found.neighbors.len(), titles.len() - 1);
    assert_eq!(
        found.neighbors.last().unwrap().title,
        leaves[leaves.len() - 2]
    );
}

#[sqlx::test(migrator = "noera::common::database::MIGRATOR")]
async fn unknown_start_and_bad_inputs_are_refused(pool: PgPool) {
    let request: NeighborRequest = NeighborRequest::new(Uuid::nil(), 1, None).unwrap();

    let unknown: Result<Neighborhood, Error> = EdgeService::new(pool).neighbors(request).await;

    assert!(matches!(unknown, Err(Error::NodeNotFound)));
    for (depth, relation) in [(0, None), (MAX_DEPTH + 1, None), (1, Some("Depends on"))] {
        let relation: Option<String> = relation.map(str::to_owned);
        assert!(NeighborRequest::new(Uuid::nil(), depth, relation).is_err());
    }
}
