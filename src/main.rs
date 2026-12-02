use std::process::ExitCode;

use laravel::model;
use laravel::prelude::*;

mod database;
mod handlers;
mod models;
mod routes;
mod summary;
mod support;

fn main() -> ExitCode {
    Application::configure()
        .with_auth(|auth, _| {
            // Session guard untuk model `User`. Handler bertanda `#[laravel::auth::page(..)]`
            // ada di crate biner ini (bukan crate `app`), jadi crate ini didaftarkan untuk discovery.
            auth.session::<model::Users<models::User>>()
                .discover(env!("CARGO_CRATE_NAME"));
        })
        .with_middleware(|middleware, _| {
            // Di production aplikasi berjalan di balik Nginx pada mesin yang sama. Percayai header
            // X-Forwarded-* darinya agar HTTPS, host, dan IP pengunjung terbaca dengan benar.
            middleware.trust_proxies(["127.0.0.1", "::1"]);
        })
        .with_routing(|routing, _| {
            routing.web(routes::web);
        })
        // Membuat tabel SQLite secara otomatis setiap kali aplikasi boot.
        .booted(|_app| async move { database::create_tables().await })
        .run()
}
