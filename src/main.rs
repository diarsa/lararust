use std::process::ExitCode;

use laravel::model;
use laravel::prelude::*;

mod database;
mod handlers;
mod models;
mod report;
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
            // Proxy yang header X-Forwarded-*-nya dipercaya (agar HTTPS, host, dan IP pengunjung
            // terbaca benar), dari env `TRUSTED_PROXIES`, misalnya `127.0.0.1,::1` di balik Nginx.
            // Bila tidak diisi, `trust_proxies` tidak dipanggil: di Laravel Cloud framework lalu
            // otomatis memercayai load balancer Cloud, dan di tempat lain tidak ada proxy dipercaya.
            let proxies = std::env::var("TRUSTED_PROXIES").unwrap_or_default();
            let proxies: Vec<&str> = proxies.split(',').map(str::trim).filter(|p| !p.is_empty()).collect();
            if !proxies.is_empty()
                && let Err(error) = middleware.try_trust_proxies(proxies)
            {
                eprintln!("TRUSTED_PROXIES tidak valid, tidak ada proxy yang dipercaya: {error}");
            }
        })
        .with_routing(|routing, _| {
            routing.web(routes::web);
        })
        // Membuat tabel MySQL secara otomatis setiap kali aplikasi boot.
        .booted(|_app| async move { database::create_tables().await })
        .run()
}
