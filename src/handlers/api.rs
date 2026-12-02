//! `GET /api/summary`: ringkasan saldo per buku kas dan transaksi terbaru dalam JSON.

use laravel::auth::Authenticated;
use laravel::axum::Json;
use laravel::prelude::Query;
use serde::Serialize;

use crate::models::User;
use crate::summary::{self, CashbookFilter, CashbookSummary, Totals, TransactionView};

const RECENT_LIMIT: u64 = 10;

#[derive(Serialize)]
pub struct ApiUser {
    pub id: i64,
    pub name: String,
    pub email: String,
}

#[derive(Serialize)]
pub struct SummaryResponse {
    pub user: ApiUser,
    pub active_cashbook_id: Option<i64>,
    pub totals: Totals,
    pub cashbooks: Vec<CashbookSummary>,
    pub recent_transactions: Vec<TransactionView>,
}

/// Mendukung `?cashbook_id=...` yang sama dengan dashboard untuk total dan transaksi terbaru.
pub async fn summary(
    Authenticated(user): Authenticated<User>,
    Query(filter): Query<CashbookFilter>,
) -> laravel::Result<Json<SummaryResponse>> {
    let cashbooks = summary::cashbooks_for(user.id).await?;
    let active_cashbook_id = summary::active_cashbook(filter.cashbook_id, &cashbooks);
    let totals = summary::totals(&cashbooks, active_cashbook_id);
    let recent_transactions =
        summary::recent_transactions(&user, active_cashbook_id, &cashbooks, RECENT_LIMIT).await?;

    Ok(Json(SummaryResponse {
        user: ApiUser {
            id: user.id,
            name: user.name.clone(),
            email: user.email.clone(),
        },
        active_cashbook_id,
        totals,
        cashbooks,
        recent_transactions,
    }))
}
