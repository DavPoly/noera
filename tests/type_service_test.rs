//! Defining and listing node types against a real Postgres.

// A failed expectation is how a test fails.
#![allow(clippy::unwrap_used)]

mod support;

use std::sync::Arc;

use noera::common::errors::Error;
use noera::graph::node_model::{ListRequest, NewNode, Node, NodeList};
use noera::graph::node_service::NodeService;
use noera::graph::node_types::type_model::{NewNodeType, NodeType};
use noera::graph::node_types::type_service::TypeService;
use sqlx::PgPool;
use support::WordEmbedder;

#[sqlx::test(migrator = "noera::common::database::MIGRATOR")]
async fn types_are_listed_by_name(pool: PgPool) {
    let service: TypeService = TypeService::new(pool);
    let recipe: NewNodeType = NewNodeType::new("recipe", "Dishes").unwrap();
    let book: NewNodeType = NewNodeType::new("book", "Books read").unwrap();
    service.define(recipe, || -> bool { false }).await.unwrap();
    service.define(book, || -> bool { false }).await.unwrap();

    let types: Vec<NodeType> = service.list().await.unwrap();

    let names: Vec<&str> = types
        .iter()
        .map(|node_type: &NodeType| -> &str { &node_type.name })
        .collect();
    assert_eq!(names, ["book", "note", "recipe"]);
}

#[sqlx::test(migrator = "noera::common::database::MIGRATOR")]
async fn existing_type_is_never_overwritten(pool: PgPool) {
    let service: TypeService = TypeService::new(pool);
    let recipe: NewNodeType = NewNodeType::new("recipe", "Dishes").unwrap();
    service.define(recipe, || -> bool { false }).await.unwrap();

    let other: NewNodeType = NewNodeType::new("recipe", "Other").unwrap();
    let repeated: Result<NodeType, Error> = service.define(other, || -> bool { false }).await;

    assert!(matches!(repeated, Err(Error::NodeTypeExists)));
    let types: Vec<NodeType> = service.list().await.unwrap();
    let description: Option<&str> = types
        .iter()
        .find(|node_type: &&NodeType| -> bool { node_type.name == "recipe" })
        .map(|node_type: &NodeType| -> &str { &node_type.description });
    assert_eq!(description, Some("Dishes"));
}

#[sqlx::test(migrator = "noera::common::database::MIGRATOR")]
async fn cancelled_definition_saves_nothing(pool: PgPool) {
    let service: TypeService = TypeService::new(pool);
    let recipe: NewNodeType = NewNodeType::new("recipe", "Dishes").unwrap();

    let cancelled: Result<NodeType, Error> = service.define(recipe, || -> bool { true }).await;

    assert!(matches!(cancelled, Err(Error::Cancelled)));
    let types: Vec<NodeType> = service.list().await.unwrap();
    assert!(
        types
            .iter()
            .all(|node_type: &NodeType| -> bool { node_type.name != "recipe" })
    );
}

#[sqlx::test(migrator = "noera::common::database::MIGRATOR")]
async fn node_is_saved_and_listed_under_a_defined_type(pool: PgPool) {
    let recipe: NewNodeType = NewNodeType::new("recipe", "Dishes").unwrap();
    TypeService::new(pool.clone())
        .define(recipe, || -> bool { false })
        .await
        .unwrap();
    let nodes: NodeService = NodeService::new(pool, Arc::new(WordEmbedder));
    let cake: NewNode =
        NewNode::new("recipe".to_owned(), "Cake".to_owned(), "Lemon".to_owned()).unwrap();

    let saved: Node = nodes.create(cake, || -> bool { false }).await.unwrap();
    let request: ListRequest = ListRequest::new(Some("recipe".to_owned()), false).unwrap();
    let listed: NodeList = nodes.list(request).await.unwrap();

    assert_eq!(listed.total, 1);
    assert_eq!(listed.nodes[0].id, saved.id);
    assert_eq!(listed.nodes[0].node_type, "recipe");
}
