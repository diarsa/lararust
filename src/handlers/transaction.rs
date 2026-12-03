//! Simpan, edit, dan hapus transaksi milik user yang sedang login.

use laravel::auth::Authenticated;
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::view::View;

use crate::models::{Cashbook, EXPENSE, INCOME, Transaction, User};
use crate::handlers::transfer;
use crate::summary;
use crate::support::{filled, is_valid_date, rupiah, safe_return_url};

/// Field form tambah dan edit transaksi.
#[laravel::input]
pub struct TransactionInput {
    pub cashbook_id: Option<i64>,
    pub date: Option<String>,
    /// `income` atau `expense` (kolom `type` di database).
    pub kind: Option<String>,
    pub category: Option<String>,
    pub note: Option<String>,
    pub amount: Option<i64>,
    /// Hanya di form edit: alamat riwayat (dengan filter dan halaman) untuk kembali setelah simpan.
    pub back: Option<String>,
}

/// Isi form yang sudah lolos validasi.
struct Valid {
    cashbook_id: i64,
    date: String,
    kind: &'static str,
    category: String,
    note: Option<String>,
    amount: i64,
}

/// Validasi bersama untuk tambah dan edit. `Err` berisi pesan untuk ditampilkan ke user.
/// Field wajib yang tidak terkirim sama sekali menghasilkan 422, sama seperti sebelumnya.
fn validate(input: TransactionInput) -> laravel::Result<Result<Valid, &'static str>> {
    let cashbook_id = input.cashbook_id.or_abort(422)?;
    let date = filled(input.date).or_abort(422)?;
    let kind = filled(input.kind).or_abort(422)?;
    let category = filled(input.category).or_abort(422)?;
    let note = filled(input.note);
    let amount = input.amount.or_abort(422)?;

    let kind = match kind.as_str() {
        INCOME => INCOME,
        EXPENSE => EXPENSE,
        _ => return Ok(Err("Jenis transaksi harus Pemasukan atau Pengeluaran.")),
    };
    if !is_valid_date(&date) {
        return Ok(Err("Tanggal tidak valid."));
    }
    if amount <= 0 {
        return Ok(Err("Nominal harus lebih dari 0."));
    }
    if category.chars().count() > 100 {
        return Ok(Err("Kategori maksimal 100 karakter."));
    }
    if note.as_ref().is_some_and(|note| note.chars().count() > 255) {
        return Ok(Err("Keterangan maksimal 255 karakter."));
    }

    Ok(Ok(Valid { cashbook_id, date, kind, category, note, amount }))
}

/// Buku kas tujuan wajib milik user ini; milik user lain menghasilkan 404.
async fn owned_cashbook(user: &User, id: i64) -> laravel::Result<Cashbook> {
    user.cashbooks().filter(Cashbook::id.eq(id)).first().await?.or_abort(404)
}

/// Transaksi milik user ini; milik user lain menghasilkan 404.
async fn owned_transaction(user: &User, id: i64) -> laravel::Result<Transaction> {
    user.transactions().filter(Transaction::id.eq(id)).first().await?.or_abort(404)
}

/// `POST /transactions`
pub async fn store(Authenticated(user): Authenticated<User>, request: Request) -> laravel::Result<Redirect> {
    let input = request.parse::<TransactionInput>()?;
    let valid = match validate(input)? {
        Ok(valid) => valid,
        Err(message) => return Ok(Redirect::back().with_input(&request).with("error", message)),
    };
    let cashbook = owned_cashbook(&user, valid.cashbook_id).await?;

    create!(Transaction {
        user: &user,
        cashbook: &cashbook,
        date: valid.date.as_str(),
        kind: valid.kind,
        category: valid.category.as_str(),
        note: valid.note,
        amount: valid.amount,
    })
    .await?;

    Ok(Redirect::back().with("success", format!("Transaksi dicatat di \"{}\".", cashbook.name)))
}

/// `?back=..` pada halaman edit.
#[laravel::query]
pub struct EditQuery {
    pub back: Option<String>,
}

/// `GET /transactions/{id}/edit`
pub async fn edit(
    Authenticated(user): Authenticated<User>,
    Params(id): Params<i64>,
    Query(query): Query<EditQuery>,
) -> laravel::Result<View> {
    let transaction = owned_transaction(&user, id).await?;
    // Sisi transfer tidak diedit satu per satu (kedua sisi harus sama); hapus lalu buat ulang.
    transaction.transfer_id.is_none().then_some(()).or_abort(403)?;
    let books = summary::cashbooks_for(user.id).await?;
    let back = safe_return_url(query.back.as_deref());
    let amount_display = rupiah(transaction.amount);

    Ok(view(
        "transaction_edit.html",
        data! { user, books, transaction, back, amount_display },
    ))
}

/// `POST /transactions/{id}/update`: simpan perubahan, lalu kembali ke riwayat asal.
pub async fn update(
    Authenticated(user): Authenticated<User>,
    Params(id): Params<i64>,
    request: Request,
) -> laravel::Result<Redirect> {
    let mut transaction = owned_transaction(&user, id).await?;
    transaction.transfer_id.is_none().then_some(()).or_abort(403)?;
    let input = request.parse::<TransactionInput>()?;
    let back = safe_return_url(input.back.as_deref());
    let valid = match validate(input)? {
        Ok(valid) => valid,
        // Kembali ke form edit (alamatnya masih membawa `?back=..`) dengan isian sebelumnya.
        Err(message) => return Ok(Redirect::back().with_input(&request).with("error", message)),
    };
    let cashbook = owned_cashbook(&user, valid.cashbook_id).await?;

    update!(transaction {
        cashbook: &cashbook,
        date: valid.date.as_str(),
        kind: valid.kind,
        category: valid.category.as_str(),
        note: valid.note,
        amount: valid.amount,
    })
    .await?;

    Ok(Redirect::to(back).with("success", format!("Transaksi di \"{}\" sudah diperbarui.", cashbook.name)))
}

/// `POST /transactions/{id}/delete`. Untuk sisi transfer, kedua sisi dan transfernya ikut dihapus.
pub async fn destroy(Authenticated(user): Authenticated<User>, Params(id): Params<i64>) -> laravel::Result<Redirect> {
    let transaction = owned_transaction(&user, id).await?;

    if let Some(transfer_id) = transaction.transfer_id {
        transfer::delete_transfer(&user, transfer_id).await?;
        return Ok(Redirect::back().with("success", "Transfer sudah dihapus dari kedua buku kas."));
    }

    transaction.delete().await?;

    Ok(Redirect::back().with("success", "Transaksi sudah dihapus."))
}
