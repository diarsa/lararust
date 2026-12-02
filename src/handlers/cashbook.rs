//! Tambah dan hapus buku kas milik user yang sedang login.

use laravel::auth::Authenticated;
use laravel::model::create;
use laravel::prelude::*;

use crate::models::{Cashbook, User};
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

    cashbook.transactions().delete().await?;
    cashbook.delete().await?;

    Ok(Redirect::to("/").with("success", format!("Buku kas \"{name}\" beserta transaksinya sudah dihapus.")))
}
