//! Dashboard: daftar buku kas, ringkasan saldo, form transaksi, dan riwayat yang bisa dicari.

use laravel::auth::Authenticated;
use laravel::axum::http::Uri;
use laravel::prelude::*;
use laravel::view::View;

use crate::models::User;
use crate::summary::{self, Search, TransactionFilter};

const PER_PAGE: u64 = 25;

/// `GET /` dengan query opsional `?cashbook_id=..&q=..&kind=..&from=..&to=..&page=..`
#[laravel::auth::page(home)]
pub async fn index(
    Authenticated(user): Authenticated<User>,
    Query(filter): Query<TransactionFilter>,
    uri: Uri,
) -> laravel::Result<View> {
    let books = summary::cashbooks_for(user.id).await?;
    let active_id = summary::active_cashbook(filter.cashbook_id, &books);
    let totals = summary::totals(&books, active_id);
    let search = Search::from_filter(&filter);
    let transactions = summary::search_transactions(&user, active_id, &search, &books, PER_PAGE).await?;

    // Alamat halaman ini (beserta filter dan nomor halaman), dipakai tombol Edit untuk kembali.
    let current_url = uri.path_and_query().map_or("/", |path| path.as_str()).to_owned();

    Ok(view(
        "dashboard.html",
        data! { user, books, active_id, totals, search, transactions, current_url },
    ))
}
