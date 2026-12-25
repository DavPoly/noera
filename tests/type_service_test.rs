//! Defining and listing node types against a real Postgres.

// A failed expectation is how a test fails.
#![allow(clippy::unwrap_used)]

use noera::common::errors::Error;
use noera::graph::node_types::type_model::{NewNodeType, NodeType};
use noera::graph::node_types::type_service::TypeService;
use sqlx::PgPool;

#[sqlx::test(migrator = "noera::common::database::MIGRATOR")]
async fn types_are_listed_by_name_and_never_overwritten(pool: PgPool) {
    let service: TypeService = TypeService::new(pool);
    let recipe: NewNodeType = NewNodeType::new("recipe".to_owned(), "Dishes").unwrap();
    let book: NewNodeType = NewNodeType::new("book".to_owned(), "Books read").unwrap();
    service.define(recipe, || -> bool { false }).await.unwrap();
    service.define(book, || -> bool { false }).await.unwrap();

    let other: NewNodeType = NewNodeType::new("recipe".to_owned(), "Other").unwrap();
    let repeated: Result<NodeType, Error> = service.define(other, || -> bool { false }).await;

    assert!(matches!(repeated, Err(Error::NodeTypeExists)));
    let types: Vec<NodeType> = service.list().await.unwrap();
    let names: Vec<&str> = types
        .iter()
        .map(|node_type: &NodeType| -> &str { &node_type.name })
        .collect();
    assert_eq!(names, ["book", "note", "recipe"]);
    assert_eq!(types[2].description, "Dishes");
}

#[sqlx::test(migrator = "noera::common::database::MIGRATOR")]
async fn cancelled_definition_saves_nothing(pool: PgPool) {
    let service: TypeService = TypeService::new(pool);
    let recipe: NewNodeType = NewNodeType::new("recipe".to_owned(), "Dishes").unwrap();

    let cancelled: Result<NodeType, Error> = service.define(recipe, || -> bool { true }).await;

    assert!(matches!(cancelled, Err(Error::Cancelled)));
    let types: Vec<NodeType> = service.list().await.unwrap();
    assert!(
        types
            .iter()
            .all(|node_type: &NodeType| -> bool { node_type.name != "recipe" })
    );
}
