//! Simpan dan hapus transaksi milik user yang sedang login.

use laravel::auth::Authenticated;
use laravel::model::create;
use laravel::prelude::*;

use crate::models::{Cashbook, EXPENSE, INCOME, Transaction, User};
use crate::support::{filled, is_valid_date};

#[laravel::input]
pub struct StoreTransaction {
    pub cashbook_id: Option<i64>,
    pub date: Option<String>,
    /// `income` atau `expense` (kolom `type` di database).
    pub kind: Option<String>,
    pub category: Option<String>,
    pub note: Option<String>,
    pub amount: Option<i64>,
}

/// `POST /transactions`
pub async fn store(Authenticated(user): Authenticated<User>, request: Request) -> laravel::Result<Redirect> {
    let input = request.parse::<StoreTransaction>()?;
    let cashbook_id = input.cashbook_id.or_abort(422)?;
    let date = filled(input.date).or_abort(422)?;
    let kind = filled(input.kind).or_abort(422)?;
    let category = filled(input.category).or_abort(422)?;
    let note = filled(input.note);
    let amount = input.amount.or_abort(422)?;

    let back = |message: &str| Redirect::back().with_input(&request).with("error", message);

    let kind = match kind.as_str() {
        INCOME => INCOME,
        EXPENSE => EXPENSE,
        _ => return Ok(back("Jenis transaksi harus Pemasukan atau Pengeluaran.")),
    };
    if !is_valid_date(&date) {
        return Ok(back("Tanggal tidak valid."));
    }
    if amount <= 0 {
        return Ok(back("Nominal harus lebih dari 0."));
    }
    if category.chars().count() > 100 {
        return Ok(back("Kategori maksimal 100 karakter."));
    }

    // Buku kas tujuan wajib milik user ini.
    let cashbook = user
        .cashbooks()
        .filter(Cashbook::id.eq(cashbook_id))
        .first()
        .await?
        .or_abort(404)?;

    create!(Transaction {
        user: &user,
        cashbook: &cashbook,
        date: date.as_str(),
        kind,
        category: category.as_str(),
        note,
        amount,
    })
    .await?;

    Ok(Redirect::back().with("success", format!("Transaksi dicatat di \"{}\".", cashbook.name)))
}

/// `POST /transactions/{id}/delete`
pub async fn destroy(Authenticated(user): Authenticated<User>, Params(id): Params<i64>) -> laravel::Result<Redirect> {
    let transaction = user
        .transactions()
        .filter(Transaction::id.eq(id))
        .first()
        .await?
        .or_abort(404)?;

    transaction.delete().await?;

    Ok(Redirect::back().with("success", "Transaksi sudah dihapus."))
}
