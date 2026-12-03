//! Tambah dan hapus buku kas milik user yang sedang login.

use laravel::auth::Authenticated;
use laravel::model::create;
use laravel::prelude::*;

use laravel::db;

use crate::handlers::transfer;
use crate::models::{Cashbook, Transfer, User};
use crate::support::filled;

#[laravel::input]
pub struct StoreCashbook {
    pub name: Option<String>,
    pub description: Option<String>,
}

/// `POST /cashbooks`
pub async fn store(Authenticated(user): Authenticated<User>, request: Request) -> laravel::Result<Redirect> {
    let input = request.parse::<StoreCashbook>()?;
    let name = filled(input.name).or_abort(422)?;
    let description = filled(input.description);

    if name.chars().count() > 100 {
        return Ok(Redirect::back()
            .with_input(&request)
            .with("error", "Nama buku kas maksimal 100 karakter."));
    }

    let cashbook = create!(Cashbook {
        user: &user,
        name: name.as_str(),
        description,
    })
    .await?;

    Ok(Redirect::to(format!("/?cashbook_id={}", cashbook.id))
        .with("success", format!("Buku kas \"{}\" berhasil ditambahkan.", cashbook.name)))
}

/// `POST /cashbooks/{id}/delete`: hapus buku kas beserta semua transaksinya.
pub async fn destroy(Authenticated(user): Authenticated<User>, Params(id): Params<i64>) -> laravel::Result<Redirect> {
    // Dicari lewat relasi `user.cashbooks()`, jadi buku kas milik user lain menghasilkan 404.
    let cashbook = user
        .cashbooks()
        .filter(Cashbook::id.eq(id))
        .first()
        .await?
        .or_abort(404)?;
    let name = cashbook.name.clone();

    db::transaction(async |_tx| {
        // Transfer yang melibatkan buku kas ini juga punya sisi di buku kas lain. Sisi itu ikut
        // dihapus, supaya saldo buku kas lain tidak menyimpan setengah transfer.
        let transfer_ids: Vec<i64> = user
            .transfers()
            .filter(Transfer::from_cashbook_id.eq(id) | Transfer::to_cashbook_id.eq(id))
            .get()
            .await?
            .into_iter()
            .map(|transfer| transfer.id)
            .collect();
        for transfer_id in transfer_ids {
            transfer::delete_transfer(&user, transfer_id).await?;
        }

        cashbook.transactions().delete().await?;
        cashbook.delete().await?;
        Ok(())
    })
    .await?;

    Ok(Redirect::to("/").with("success", format!("Buku kas \"{name}\" beserta transaksinya sudah dihapus.")))
}
