use crate::AppResult;
use crate::adapter::DbConn;
use crate::domain::{
    order,
    order::detail::{Detail, Id, OrderDetailRepository},
};
use crate::errors::Kind::Internal;
use async_trait::async_trait;

pub(super) struct RejectDetail<R>(pub R);

#[async_trait]
impl<R: OrderDetailRepository> OrderDetailRepository for RejectDetail<R> {
    async fn find(&self, db: DbConn<'_>) -> AppResult<Vec<Detail>> {
        self.0.find(db).await
    }

    async fn find_by_order(&self, db: DbConn<'_>, id: &order::Id) -> AppResult<Vec<Detail>> {
        self.0.find_by_order(db, id).await
    }

    async fn get(&self, db: DbConn<'_>, id: &Id) -> AppResult<Detail> {
        self.0.get(db, id).await
    }

    async fn get_multi(&self, db: DbConn<'_>, ids: Vec<&Id>) -> AppResult<Vec<Detail>> {
        self.0.get_multi(db, ids).await
    }

    async fn get_multi_by_order(
        &self,
        db: DbConn<'_>,
        ids: Vec<&order::Id>,
    ) -> AppResult<Vec<Detail>> {
        self.0.get_multi_by_order(db, ids).await
    }

    async fn insert(&self, db: DbConn<'_>, detail: Detail) -> AppResult<()> {
        if detail.product_name.as_ref() == "rejected test item" {
            return Err(Internal.with("injected order detail failure"));
        }
        self.0.insert(db, detail).await
    }

    async fn update(&self, db: DbConn<'_>, detail: Detail) -> AppResult<()> {
        self.0.update(db, detail).await
    }

    async fn delete(&self, db: DbConn<'_>, id: &Id) -> AppResult<()> {
        self.0.delete(db, id).await
    }
}
