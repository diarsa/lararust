//! Dashboard: daftar buku kas, ringkasan saldo, form transaksi, dan riwayat.

use laravel::auth::Authenticated;
use laravel::prelude::*;
use laravel::view::View;

use crate::models::User;
use crate::summary::{self, CashbookFilter};

const RECENT_LIMIT: u64 = 50;

/// `GET /` dan `GET /?cashbook_id=...`
#[laravel::auth::page(home)]
pub async fn index(
    Authenticated(user): Authenticated<User>,
    Query(filter): Query<CashbookFilter>,
) -> laravel::Result<View> {
    let books = summary::cashbooks_for(user.id).await?;
    let active_id = summary::active_cashbook(&filter, &books);
    let totals = summary::totals(&books, active_id);
    let transactions = summary::recent_transactions(&user, active_id, &books, RECENT_LIMIT).await?;

    Ok(view(
        "dashboard.html",
        data! { user, books, active_id, totals, transactions },
    ))
}
