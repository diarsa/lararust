//! Laporan kas per periode: saldo awal, ringkasan, rekap per kategori, dan daftar transaksi
//! dengan saldo berjalan. Dipakai halaman cetak (`/laporan`) dan unduhan CSV (`/laporan/csv`).

use std::collections::HashMap;

use laravel::db;
use laravel::time::civil::Date;
use laravel::time::{ToSpan, tz};
use serde::Serialize;

use crate::models::{INCOME, Transaction, User};
use crate::summary::CashbookSummary;
use crate::support::{filled, is_valid_date, rupiah, tanggal};

/// Zona waktu laporan: WIB (UTC+7). `laravel::now()` selalu UTC, padahal "hari ini" bagi user
/// di Indonesia bisa berbeda tanggal antara pukul 00.00 dan 07.00 WIB.
fn jakarta() -> tz::TimeZone {
    tz::TimeZone::fixed(tz::offset(7))
}

/// Tanggal hari ini menurut WIB.
pub fn today() -> Date {
    laravel::now().with_time_zone(jakarta()).date()
}

/// `?cashbook_id=..&from=YYYY-MM-DD&to=YYYY-MM-DD`
#[laravel::query]
pub struct ReportFilter {
    pub cashbook_id: Option<i64>,
    pub from: Option<String>,
    pub to: Option<String>,
}

/// Rentang tanggal laporan (inklusif). Bawaannya: awal bulan ini sampai hari ini.
#[derive(Debug, Clone, Serialize)]
pub struct Period {
    pub from: String,
    pub to: String,
}

impl Period {
    pub fn from_filter(filter: &ReportFilter) -> Self {
        let today = today();
        let date = |value: &Option<String>| filled(value.clone()).filter(|date| is_valid_date(date));
        let from = date(&filter.from).unwrap_or_else(|| today.first_of_month().to_string());
        let to = date(&filter.to).unwrap_or_else(|| today.to_string());
        // Rentang terbalik ditukar.
        if from > to { Self { from: to, to: from } } else { Self { from, to } }
    }
}

/// Pilihan cepat periode di halaman laporan.
#[derive(Debug, Clone, Serialize)]
pub struct Preset {
    pub label: &'static str,
    pub from: String,
    pub to: String,
}

pub fn presets() -> Vec<Preset> {
    let today = today();
    let this_month = today.first_of_month();
    let last_month = this_month.saturating_sub(1.month());
    let preset = |label, from: Date, to: Date| Preset { label, from: from.to_string(), to: to.to_string() };
    vec![
        preset("Bulan ini", this_month, today),
        preset("Bulan lalu", last_month, last_month.last_of_month()),
        preset("30 hari terakhir", today.saturating_sub(29.days()), today),
        preset("Tahun ini", today.first_of_year(), today),
        preset("Tahun lalu", today.first_of_year().saturating_sub(1.year()), today.first_of_year().saturating_sub(1.day())),
    ]
}

/// Satu kategori di rekap, dengan persentase terhadap total jenisnya.
#[derive(Debug, Clone, Serialize)]
pub struct CategoryLine {
    pub category: String,
    pub total: i64,
    pub total_display: String,
    pub count: i64,
    pub percent: String,
    /// Lebar bilah grafik dalam persen (0-100).
    pub bar: f64,
}

/// Satu baris daftar transaksi laporan.
#[derive(Debug, Clone, Serialize)]
pub struct ReportRow {
    pub date: String,
    pub date_display: String,
    pub cashbook_name: String,
    pub category: String,
    pub note: Option<String>,
    pub is_income: bool,
    pub is_transfer: bool,
    pub amount: i64,
    pub amount_display: String,
    /// Saldo setelah transaksi ini.
    pub balance: i64,
    pub balance_display: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct Report {
    pub label: String,
    pub is_all: bool,
    pub period: Period,
    pub from_display: String,
    pub to_display: String,
    pub opening: i64,
    pub income: i64,
    pub expense: i64,
    pub transfer_in: i64,
    pub transfer_out: i64,
    pub closing: i64,
    pub opening_display: String,
    pub income_display: String,
    pub expense_display: String,
    pub transfer_in_display: String,
    pub transfer_out_display: String,
    pub closing_display: String,
    /// Total kolom Masuk/Keluar di rincian (termasuk transfer).
    pub total_in_display: String,
    pub total_out_display: String,
    pub net_display: String,
    pub net_is_negative: bool,
    pub income_categories: Vec<CategoryLine>,
    pub expense_categories: Vec<CategoryLine>,
    pub rows: Vec<ReportRow>,
    /// Banyak transaksi di periode ini (bisa lebih banyak dari `rows` bila dibatasi).
    pub total_rows: i64,
    pub truncated: bool,
    pub printed_at: String,
}

#[derive(db::FromRow)]
struct CategoryRow {
    kind: String,
    is_transfer: i64,
    category: String,
    total: i64,
    count: i64,
}

/// Menyusun laporan untuk buku kas `active` (atau semua bila `None`) dalam `period`.
/// `row_limit` membatasi daftar transaksi (halaman cetak); `None` untuk semua (CSV).
pub async fn build(
    user: &User,
    active: Option<i64>,
    books: &[CashbookSummary],
    period: Period,
    row_limit: Option<u64>,
) -> laravel::Result<Report> {
    let user_id = user.id;
    let (from, to) = (period.from.as_str(), period.to.as_str());

    // Saldo awal: semua transaksi sebelum tanggal awal (termasuk transfer, karena transfer
    // memengaruhi saldo per buku kas; untuk semua buku kas, kedua sisinya saling meniadakan).
    let opening: i64 = db::query!(
        "SELECT COALESCE(SUM(CASE WHEN type = 'income' THEN amount ELSE -amount END), 0)
        FROM transactions
        WHERE user_id = {user_id}
            AND date < {from}
            AND ({active} IS NULL OR cashbook_id = {active})"
    )
    .scalar()
    .await?
    .unwrap_or(0);

    let categories: Vec<CategoryRow> = db::query!(
        "SELECT
            type AS kind,
            (transfer_id IS NOT NULL) AS is_transfer,
            category,
            SUM(amount) AS total,
            COUNT(*) AS count
        FROM transactions
        WHERE user_id = {user_id}
            AND date BETWEEN {from} AND {to}
            AND ({active} IS NULL OR cashbook_id = {active})
        GROUP BY type, (transfer_id IS NOT NULL), category
        ORDER BY total DESC"
    )
    .select_as()
    .await?;

    let mut income = 0;
    let mut expense = 0;
    let mut transfer_in = 0;
    let mut transfer_out = 0;
    let mut total_rows = 0;
    let mut income_lines = Vec::new();
    let mut expense_lines = Vec::new();
    for row in categories {
        total_rows += row.count;
        match (row.kind == INCOME, row.is_transfer != 0) {
            (true, true) => transfer_in += row.total,
            (false, true) => transfer_out += row.total,
            (true, false) => {
                income += row.total;
                income_lines.push(row);
            }
            (false, false) => {
                expense += row.total;
                expense_lines.push(row);
            }
        }
    }
    let lines = |rows: Vec<CategoryRow>, total: i64| -> Vec<CategoryLine> {
        let largest = rows.first().map_or(1, |row| row.total.max(1));
        rows.into_iter()
            .map(|row| {
                let share = if total > 0 { row.total as f64 * 100.0 / total as f64 } else { 0.0 };
                CategoryLine {
                    total_display: rupiah(row.total),
                    percent: format!("{share:.1}%").replace('.', ","),
                    bar: (row.total as f64 * 100.0 / largest as f64).clamp(0.0, 100.0),
                    category: row.category,
                    total: row.total,
                    count: row.count,
                }
            })
            .collect()
    };

    let names: HashMap<i64, &str> = books.iter().map(|book| (book.id, book.name.as_str())).collect();
    let mut query = user
        .transactions()
        .filter(active.map(|id| Transaction::cashbook_id.eq(id)))
        .filter(Transaction::date.ge(from))
        .filter(Transaction::date.le(to))
        .oldest(Transaction::date)
        .oldest(Transaction::id);
    if let Some(limit) = row_limit {
        query = query.limit(limit);
    }
    let transactions = query.get().await?;

    let mut balance = opening;
    let rows: Vec<ReportRow> = transactions
        .into_iter()
        .map(|transaction| {
            let is_income = transaction.kind == INCOME;
            balance += if is_income { transaction.amount } else { -transaction.amount };
            ReportRow {
                date_display: tanggal(&transaction.date),
                date: transaction.date,
                cashbook_name: names
                    .get(&transaction.cashbook_id)
                    .map_or_else(|| "-".to_owned(), |name| (*name).to_owned()),
                category: transaction.category,
                note: transaction.note,
                is_income,
                is_transfer: transaction.transfer_id.is_some(),
                amount_display: rupiah(transaction.amount),
                amount: transaction.amount,
                balance,
                balance_display: rupiah(balance),
            }
        })
        .collect();

    let net = income - expense + transfer_in - transfer_out;
    let closing = opening + net;
    let label = active
        .and_then(|id| names.get(&id))
        .map_or_else(|| "Semua Buku Kas".to_owned(), |name| (*name).to_owned());
    let printed_at = laravel::now().with_time_zone(jakarta()).strftime("%d/%m/%Y %H:%M WIB").to_string();

    Ok(Report {
        label,
        is_all: active.is_none(),
        from_display: tanggal(&period.from),
        to_display: tanggal(&period.to),
        period,
        opening,
        income,
        expense,
        transfer_in,
        transfer_out,
        closing,
        opening_display: rupiah(opening),
        income_display: rupiah(income),
        expense_display: rupiah(expense),
        transfer_in_display: rupiah(transfer_in),
        transfer_out_display: rupiah(transfer_out),
        closing_display: rupiah(closing),
        total_in_display: rupiah(income + transfer_in),
        total_out_display: rupiah(expense + transfer_out),
        net_display: rupiah(net),
        net_is_negative: net < 0,
        income_categories: lines(income_lines, income),
        expense_categories: lines(expense_lines, expense),
        truncated: (rows.len() as i64) < total_rows,
        rows,
        total_rows,
        printed_at,
    })
}

/// Satu sel CSV: dikutip bila perlu, dan teks yang diawali `= + - @` diberi awalan `'` agar
/// tidak dijalankan sebagai rumus oleh Excel (CSV injection).
fn csv_cell(value: &str) -> String {
    let value = if value.starts_with(['=', '+', '-', '@', '\t', '\r']) { format!("'{value}") } else { value.to_owned() };
    if value.contains([';', '"', '\n', '\r']) {
        format!("\"{}\"", value.replace('"', "\"\""))
    } else {
        value
    }
}

/// CSV laporan, dipisah titik koma (bawaan Excel berbahasa Indonesia), diawali BOM UTF-8.
pub fn to_csv(report: &Report) -> String {
    let mut csv = String::from("\u{feff}");
    let mut line = |cells: &[String]| {
        csv.push_str(&cells.iter().map(|cell| csv_cell(cell)).collect::<Vec<_>>().join(";"));
        csv.push_str("\r\n");
    };
    line(&["Tanggal", "Buku Kas", "Jenis", "Kategori", "Keterangan", "Masuk", "Keluar", "Saldo"].map(String::from));
    line(&[
        report.period.from.clone(),
        report.label.clone(),
        "Saldo awal".into(),
        String::new(),
        String::new(),
        String::new(),
        String::new(),
        report.opening.to_string(),
    ]);
    for row in &report.rows {
        let kind = match (row.is_transfer, row.is_income) {
            (true, true) => "Transfer masuk",
            (true, false) => "Transfer keluar",
            (false, true) => "Pemasukan",
            (false, false) => "Pengeluaran",
        };
        line(&[
            row.date.clone(),
            row.cashbook_name.clone(),
            kind.into(),
            row.category.clone(),
            row.note.clone().unwrap_or_default(),
            if row.is_income { row.amount.to_string() } else { String::new() },
            if row.is_income { String::new() } else { row.amount.to_string() },
            row.balance.to_string(),
        ]);
    }
    csv
}
