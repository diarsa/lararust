//! Register, login, dan logout dengan `laravel::auth`, `laravel::session`, dan `laravel::hash`.

use laravel::auth::Auth;
use laravel::hash::{self, Password};
use laravel::model::create;
use laravel::prelude::*;
use laravel::view::View;

use crate::models::{Cashbook, User};
use crate::support::filled;

const MIN_PASSWORD_LENGTH: usize = 8;

#[laravel::input]
pub struct RegisterInput {
    pub name: Option<String>,
    pub email: Option<String>,
    pub password: Option<Password>,
    pub password_confirmation: Option<Password>,
}

#[laravel::input]
pub struct LoginInput {
    pub email: Option<String>,
    pub password: Option<Password>,
    /// Checkbox "Ingat saya": terkirim sebagai `on` (true) atau tidak terkirim sama sekali.
    pub remember: Option<bool>,
}

/// `GET /register`
pub async fn show_register() -> View {
    view("register.html", data! {})
}

/// `POST /register`: buat akun, buat buku kas "Kas Utama", login-kan, lalu ke `/`.
pub async fn register(auth: Auth<User>, request: Request) -> laravel::Result<Redirect> {
    let input = request.parse::<RegisterInput>()?;
    let name = filled(input.name).or_abort(422)?;
    let email = filled(input.email).or_abort(422)?.to_lowercase();
    let password = input.password.or_abort(422)?;
    let confirmation = input.password_confirmation.or_abort(422)?;

    let back = |message: &str| Redirect::back().with_input(&request).with("error", message);

    if name.chars().count() > 100 {
        return Ok(back("Nama maksimal 100 karakter."));
    }
    if email.len() > 255 || !email.contains('@') {
        return Ok(back("Format email tidak valid."));
    }
    if password.as_str().chars().count() < MIN_PASSWORD_LENGTH {
        return Ok(back("Password minimal 8 karakter."));
    }
    if password.as_str() != confirmation.as_str() {
        return Ok(back("Konfirmasi password tidak cocok."));
    }
    if User::query().filter(User::email.eq(email.as_str())).first().await?.is_some() {
        return Ok(back("Email sudah terdaftar. Silakan login."));
    }

    let password_hash = hash::make(&password).await?;
    let user = create!(User {
        name: name.as_str(),
        email: email.as_str(),
        password: password_hash,
    })
    .await?;

    create!(Cashbook {
        user: &user,
        name: "Kas Utama",
        description: Some(String::from("Buku kas default")),
    })
    .await?;

    auth.login(&user).await?;

    Ok(Redirect::to("/").with("success", format!("Selamat datang, {}! Buku kas \"Kas Utama\" sudah dibuat.", user.name)))
}

/// `GET /login`. Tamu yang membuka halaman wajib-login diarahkan ke sini.
#[laravel::auth::page(login)]
pub async fn show_login() -> View {
    view("login.html", data! {})
}

/// `POST /login`: verifikasi password dengan `laravel::hash`, lalu simpan login di sesi.
pub async fn login(auth: Auth<User>, request: Request) -> laravel::Result<Redirect> {
    let input = request.parse::<LoginInput>()?;
    let email = filled(input.email).or_abort(422)?.to_lowercase();
    let password = input.password.or_abort(422)?;
    let remember = input.remember.unwrap_or(false);

    let user = User::query().filter(User::email.eq(email.as_str())).first().await?;
    let verified = match &user {
        Some(user) => hash::check(&password, &user.password).await,
        None => false,
    };
    let Some(user) = user.filter(|_| verified) else {
        return Ok(Redirect::back()
            .with_input(&request)
            .with("error", "Email atau password salah."));
    };

    // Membuat ID sesi baru (mencegah session fixation) dan menyimpan user di sesi.
    auth.login(&user).remember(remember).await?;

    Ok(Redirect::to("/").with("success", format!("Selamat datang kembali, {}!", user.name)))
}

/// `POST /logout`: hapus login dari sesi, lalu ke `/login`.
pub async fn logout(auth: Auth<User>) -> laravel::Result<Redirect> {
    auth.logout().await?;

    Ok(Redirect::to("/login").with("success", "Anda sudah logout."))
}
