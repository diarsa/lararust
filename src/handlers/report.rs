//! `GET /laporan` (halaman siap cetak) dan `GET /laporan/csv` (unduhan untuk Excel).

use laravel::auth::Authenticated;
use laravel::axum::http::header;
use laravel::axum::response::{IntoResponse, Response};
use laravel::prelude::*;
use laravel::view::View;

use crate::models::User;
use crate::report::{self, Period, ReportFilter};
use crate::summary;

/// Banyak baris transaksi maksimal di halaman cetak. CSV selalu memuat semua baris.
const PRINT_ROW_LIMIT: u64 = 1000;

/// `GET /laporan?cashbook_id=..&from=..&to=..`
pub async fn index(
    Authenticated(user): Authenticated<User>,
    Query(filter): Query<ReportFilter>,
) -> laravel::Result<View> {
    let books = summary::cashbooks_for(user.id).await?;
    let active_id = summary::active_cashbook(filter.cashbook_id, &books);
    let period = Period::from_filter(&filter);
    let report = report::build(&user, active_id, &books, period, Some(PRINT_ROW_LIMIT)).await?;
    let presets = report::presets();
    let row_limit = PRINT_ROW_LIMIT;

    Ok(view("report.html", data! { user, books, active_id, report, presets, row_limit }))
}

/// `GET /laporan/csv?cashbook_id=..&from=..&to=..`
pub async fn csv(
    Authenticated(user): Authenticated<User>,
    Query(filter): Query<ReportFilter>,
) -> laravel::Result<Response> {
    let books = summary::cashbooks_for(user.id).await?;
    let active_id = summary::active_cashbook(filter.cashbook_id, &books);
    let period = Period::from_filter(&filter);
    let filename = format!("laporan-kas-{}-sd-{}.csv", period.from, period.to);
    let report = report::build(&user, active_id, &books, period, None).await?;

    Ok((
        [
            (header::CONTENT_TYPE, "text/csv; charset=utf-8".to_owned()),
            (header::CONTENT_DISPOSITION, format!("attachment; filename=\"{filename}\"")),
            (header::CACHE_CONTROL, "no-store".to_owned()),
        ],
        report::to_csv(&report),
    )
        .into_response())
}
