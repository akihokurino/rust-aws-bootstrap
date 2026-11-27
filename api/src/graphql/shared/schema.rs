use crate::graphql::data_loader;
use async_graphql::{EmptySubscription, ObjectType};

const MAX_QUERY_COMPLEXITY: usize = 200;
const MAX_QUERY_DEPTH: usize = 12;

pub fn new_schema_builder<Q, M>(
    app: app::App,
    query: Q,
    mutation: M,
) -> async_graphql::SchemaBuilder<Q, M, EmptySubscription>
where
    Q: ObjectType + 'static,
    M: ObjectType + 'static,
{
    let local_development = app.env.is_local_development();
    let builder = async_graphql::Schema::build(query, mutation, EmptySubscription)
        .data(app.clone())
        .data(data_loader::new_user_loader(app.clone()))
        .data(data_loader::new_order_loader(app.clone()))
        .data(data_loader::new_order_detail_loader(app));

    if local_development {
        // Playground のスキーマ取得は型参照を再帰的にたどる
        builder.limit_complexity(500).limit_depth(16)
    } else {
        builder
            .limit_complexity(MAX_QUERY_COMPLEXITY)
            .limit_depth(MAX_QUERY_DEPTH)
            .disable_introspection()
    }
}
