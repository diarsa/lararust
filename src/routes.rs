//! Rute web. Semua rute ada di grup `web` agar punya sesi, cookie, dan proteksi CSRF.

use laravel::auth::{Authenticate, RedirectIfAuthenticated};
use laravel::routing::Router;

use crate::handlers::{api, auth, cashbook, dashboard, transaction};

pub fn web(route: &mut Router) {
    // Halaman tamu: user yang sudah login diarahkan ke dashboard.
    route.middleware(RedirectIfAuthenticated).group(|route| {
        route.get("/register", auth::show_register);
        route.post("/register", auth::register);
        route.get("/login", auth::show_login);
        route.post("/login", auth::login);
    });

    // Wajib login: tamu diarahkan ke halaman bertanda `#[laravel::auth::page(login)]`.
    route.middleware(Authenticate).group(|route| {
        route.post("/logout", auth::logout);

        route.get("/", dashboard::index);

        route.post("/cashbooks", cashbook::store);
        route.post("/cashbooks/{id}/delete", cashbook::destroy);

        route.post("/transactions", transaction::store);
        route.get("/transactions/{id}/edit", transaction::edit);
        route.post("/transactions/{id}/update", transaction::update);
        route.post("/transactions/{id}/delete", transaction::destroy);

        // Didaftarkan di grup `web` (bukan `api`) agar bisa memakai sesi login yang sama.
        route.get("/api/summary", api::summary);
    });
}
