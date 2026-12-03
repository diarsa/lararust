//! Transfer dana antar buku kas milik user yang sedang login.

use laravel::auth::Authenticated;
use laravel::db;
use laravel::model::create;
use laravel::prelude::*;

use crate::models::{
    Cashbook, EXPENSE, INCOME, TRANSFER_IN_CATEGORY, TRANSFER_OUT_CATEGORY, Transaction, Transfer, User,
};
use crate::summary;
use crate::support::{filled, is_valid_date, rupiah};

/// Keterangan transfer dibatasi agar "Ke <nama buku kas>: <keterangan>" muat di kolom 255 karakter.
const MAX_NOTE_LENGTH: usize = 150;

#[laravel::input]
/// Nama field diawali `transfer_` agar isian lama (`old()`) tidak tertukar dengan form
/// "Tambah Transaksi" yang ada di halaman yang sama.
pub struct TransferInput {
    pub from_cashbook_id: Option<i64>,
    pub to_cashbook_id: Option<i64>,
    pub transfer_date: Option<String>,
    pub transfer_amount: Option<i64>,
    pub transfer_note: Option<String>,
}

/// `POST /transfers`: catat transfer sebagai dua transaksi terkait dalam satu transaksi database.
pub async fn store(Authenticated(user): Authenticated<User>, request: Request) -> laravel::Result<Redirect> {
    let input = request.parse::<TransferInput>()?;
    let from_id = input.from_cashbook_id.or_abort(422)?;
    let to_id = input.to_cashbook_id.or_abort(422)?;
    let date = filled(input.transfer_date).or_abort(422)?;
    let amount = input.transfer_amount.or_abort(422)?;
    let note = filled(input.transfer_note);

    let back = |message: &str| Redirect::back().with_input(&request).with("error", message);

    if from_id == to_id {
        return Ok(back("Buku kas asal dan tujuan harus berbeda."));
    }
    if !is_valid_date(&date) {
        return Ok(back("Tanggal tidak valid."));
    }
    if amount <= 0 {
        return Ok(back("Nominal transfer harus lebih dari 0."));
    }
    if note.as_ref().is_some_and(|note| note.chars().count() > MAX_NOTE_LENGTH) {
        return Ok(back("Keterangan transfer maksimal 150 karakter."));
    }

    // Kedua buku kas wajib milik user ini; milik user lain menghasilkan 404.
    let from = user.cashbooks().filter(Cashbook::id.eq(from_id)).first().await?.or_abort(404)?;
    let to = user.cashbooks().filter(Cashbook::id.eq(to_id)).first().await?.or_abort(404)?;

    // Saldo buku kas asal tidak boleh menjadi minus karena transfer.
    let books = summary::cashbooks_for(user.id).await?;
    let available = books.iter().find(|book| book.id == from.id).map_or(0, |book| book.balance);
    if amount > available {
        return Ok(back(&format!(
            "Saldo \"{}\" tidak cukup. Saldo tersedia {}.",
            from.name,
            rupiah(available)
        )));
    }

    let suffix = note.as_deref().map(|note| format!(": {note}")).unwrap_or_default();
    let out_note = format!("Ke {}{suffix}", to.name);
    let in_note = format!("Dari {}{suffix}", from.name);

    db::transaction(async |_tx| {
        let transfer = create!(Transfer {
            user: &user,
            from_cashbook_id: from.id,
            to_cashbook_id: to.id,
            date: date.as_str(),
            amount,
            note: note.clone(),
        })
        .await?;

        create!(Transaction {
            user: &user,
            cashbook: &from,
            date: date.as_str(),
            kind: EXPENSE,
            category: TRANSFER_OUT_CATEGORY,
            note: Some(out_note.clone()),
            amount,
            transfer_id: Some(transfer.id),
        })
        .await?;

        create!(Transaction {
            user: &user,
            cashbook: &to,
            date: date.as_str(),
            kind: INCOME,
            category: TRANSFER_IN_CATEGORY,
            note: Some(in_note.clone()),
            amount,
            transfer_id: Some(transfer.id),
        })
        .await?;

        Ok(())
    })
    .await?;

    Ok(Redirect::back().with(
        "success",
        format!("Transfer {} dari \"{}\" ke \"{}\" berhasil.", rupiah(amount), from.name, to.name),
    ))
}

/// Menghapus transfer beserta kedua transaksinya, dalam satu transaksi database.
pub async fn delete_transfer(user: &User, transfer_id: i64) -> laravel::Result<()> {
    db::transaction(async |_tx| {
        user.transactions()
            .filter(Transaction::transfer_id.eq(transfer_id))
            .delete()
            .await?;
        user.transfers().filter(Transfer::id.eq(transfer_id)).delete().await?;
        Ok(())
    })
    .await
}
