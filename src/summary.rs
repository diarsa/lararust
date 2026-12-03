//! Perhitungan saldo per buku kas dan daftar transaksi terbaru, dipakai dashboard dan API.
//!
//! Pemasukan dan pengeluaran di sini TIDAK termasuk transfer antar kas: transfer hanya
//! memindahkan dana, jadi dihitung terpisah (`transfer_in`/`transfer_out`) dan hanya
//! memengaruhi saldo masing-masing buku kas.

use std::collections::HashMap;

use laravel::db;
use laravel::pagination::Paginator;
use serde::Serialize;

use crate::models::{EXPENSE, INCOME, Transaction, User};
use crate::support::{filled, is_valid_date, rupiah, tanggal};

/// Satu baris hasil query agregat per buku kas.
#[derive(db::FromRow)]
struct CashbookRow {
    id: i64,
    name: String,
    description: Option<String>,
    income: i64,
    expense: i64,
    transfer_in: i64,
    transfer_out: i64,
    transaction_count: i64,
}

/// Ringkasan satu buku kas, siap ditampilkan atau dikirim sebagai JSON.
#[derive(Debug, Clone, Serialize)]
pub struct CashbookSummary {
    pub id: i64,
    pub name: String,
    pub description: Option<String>,
    pub income: i64,
    pub expense: i64,
    pub transfer_in: i64,
    pub transfer_out: i64,
    pub balance: i64,
    pub transaction_count: i64,
    pub income_display: String,
    pub expense_display: String,
    pub balance_display: String,
}

/// Total pemasukan, pengeluaran, dan saldo akhir untuk buku kas aktif atau semua buku kas.
#[derive(Debug, Clone, Serialize)]
pub struct Totals {
    pub label: String,
    pub income: i64,
    pub expense: i64,
    pub balance: i64,
    /// Transfer masuk dikurangi transfer keluar. Selalu 0 untuk "Semua Buku Kas".
    pub transfer_net: i64,
    pub income_display: String,
    pub expense_display: String,
    pub balance_display: String,
    pub transfer_net_display: String,
}

/// Transaksi untuk tabel riwayat, lengkap dengan nama buku kasnya.
#[derive(Debug, Clone, Serialize)]
pub struct TransactionView {
    pub id: i64,
    pub cashbook_id: i64,
    pub cashbook_name: String,
    pub date: String,
    pub date_display: String,
    #[serde(rename = "type")]
    pub kind: String,
    pub is_income: bool,
    pub category: String,
    pub note: Option<String>,
    pub amount: i64,
    pub amount_display: String,
    /// Id transfer bila transaksi ini salah satu sisi transfer antar kas.
    pub transfer_id: Option<i64>,
    pub is_transfer: bool,
}

/// Saldo setiap buku kas milik user, dihitung dengan satu query agregat `laravel::db`.
pub async fn cashbooks_for(user_id: i64) -> laravel::Result<Vec<CashbookSummary>> {
    let rows: Vec<CashbookRow> = db::query!(
        "SELECT
            c.id AS id,
            c.name AS name,
            c.description AS description,
            COALESCE(SUM(CASE WHEN t.type = 'income' AND t.transfer_id IS NULL THEN t.amount ELSE 0 END), 0) AS income,
            COALESCE(SUM(CASE WHEN t.type = 'expense' AND t.transfer_id IS NULL THEN t.amount ELSE 0 END), 0) AS expense,
            COALESCE(SUM(CASE WHEN t.type = 'income' AND t.transfer_id IS NOT NULL THEN t.amount ELSE 0 END), 0) AS transfer_in,
            COALESCE(SUM(CASE WHEN t.type = 'expense' AND t.transfer_id IS NOT NULL THEN t.amount ELSE 0 END), 0) AS transfer_out,
            COUNT(t.id) AS transaction_count
        FROM cashbooks c
        LEFT JOIN transactions t ON t.cashbook_id = c.id AND t.user_id = c.user_id
        WHERE c.user_id = {user_id}
        GROUP BY c.id, c.name, c.description
        ORDER BY c.id"
    )
    .select_as()
    .await?;

    Ok(rows
        .into_iter()
        .map(|row| {
            let balance = row.income - row.expense + row.transfer_in - row.transfer_out;
            CashbookSummary {
                id: row.id,
                name: row.name,
                description: row.description,
                income: row.income,
                expense: row.expense,
                transfer_in: row.transfer_in,
                transfer_out: row.transfer_out,
                balance,
                transaction_count: row.transaction_count,
                income_display: rupiah(row.income),
                expense_display: rupiah(row.expense),
                balance_display: rupiah(balance),
            }
        })
        .collect())
}

/// Total untuk buku kas `active`, atau untuk semua buku kas bila `None`.
pub fn totals(books: &[CashbookSummary], active: Option<i64>) -> Totals {
    let selected: Vec<&CashbookSummary> = books
        .iter()
        .filter(|book| active.is_none_or(|id| book.id == id))
        .collect();
    let income: i64 = selected.iter().map(|book| book.income).sum();
    let expense: i64 = selected.iter().map(|book| book.expense).sum();
    let balance: i64 = selected.iter().map(|book| book.balance).sum();
    let transfer_net = balance - (income - expense);
    let label = match (active, selected.first()) {
        (Some(_), Some(book)) => book.name.clone(),
        _ => "Semua Buku Kas".to_owned(),
    };

    Totals {
        label,
        income,
        expense,
        balance,
        transfer_net,
        income_display: rupiah(income),
        expense_display: rupiah(expense),
        balance_display: rupiah(balance),
        transfer_net_display: rupiah(transfer_net),
    }
}

/// Peta id buku kas ke namanya, untuk kolom "Buku Kas" di riwayat.
fn cashbook_names(books: &[CashbookSummary]) -> HashMap<i64, &str> {
    books.iter().map(|book| (book.id, book.name.as_str())).collect()
}

/// Mengubah model `Transaction` menjadi baris siap tampil.
fn to_view(transaction: Transaction, names: &HashMap<i64, &str>) -> TransactionView {
    let is_income = transaction.kind == INCOME;
    TransactionView {
        id: transaction.id,
        cashbook_id: transaction.cashbook_id,
        cashbook_name: names
            .get(&transaction.cashbook_id)
            .map_or_else(|| "-".to_owned(), |name| (*name).to_owned()),
        date_display: tanggal(&transaction.date),
        date: transaction.date,
        kind: transaction.kind,
        is_income,
        category: transaction.category,
        note: transaction.note,
        amount: transaction.amount,
        amount_display: rupiah(transaction.amount),
        is_transfer: transaction.transfer_id.is_some(),
        transfer_id: transaction.transfer_id,
    }
}

/// Transaksi terbaru milik user, opsional hanya dari satu buku kas.
pub async fn recent_transactions(
    user: &User,
    active: Option<i64>,
    books: &[CashbookSummary],
    limit: u64,
) -> laravel::Result<Vec<TransactionView>> {
    let names = cashbook_names(books);

    let transactions = user
        .transactions()
        .filter(active.map(|id| Transaction::cashbook_id.eq(id)))
        .latest(Transaction::date)
        .latest(Transaction::id)
        .limit(limit)
        .get()
        .await?;

    Ok(transactions.into_iter().map(|transaction| to_view(transaction, &names)).collect())
}

/// Query string pencarian riwayat di dashboard:
/// `?cashbook_id=..&q=..&kind=income|expense&from=YYYY-MM-DD&to=YYYY-MM-DD&page=..`.
/// Nilai yang tidak valid diabaikan, sama seperti `cashbook_id`.
#[laravel::query]
pub struct TransactionFilter {
    pub cashbook_id: Option<i64>,
    pub q: Option<String>,
    pub kind: Option<String>,
    pub from: Option<String>,
    pub to: Option<String>,
}

/// Kriteria pencarian yang sudah dibersihkan, juga dipakai untuk mengisi ulang form pencarian.
#[derive(Debug, Clone, Default, Serialize)]
pub struct Search {
    /// Teks yang dicari di kategori dan keterangan, atau nominal persis bila berupa angka.
    pub q: Option<String>,
    /// `income`, `expense` (keduanya tanpa transfer), atau `transfer`.
    pub kind: Option<&'static str>,
    pub from: Option<String>,
    pub to: Option<String>,
    /// Apakah ada kriteria yang aktif (selain buku kas).
    pub is_active: bool,
}

const MAX_SEARCH_LENGTH: usize = 100;

/// Nilai filter `kind` untuk menampilkan transaksi transfer saja.
pub const TRANSFER: &str = "transfer";

impl Search {
    pub fn from_filter(filter: &TransactionFilter) -> Self {
        let q = filled(filter.q.clone()).map(|text| text.chars().take(MAX_SEARCH_LENGTH).collect::<String>());
        let kind = match filter.kind.as_deref() {
            Some(INCOME) => Some(INCOME),
            Some(EXPENSE) => Some(EXPENSE),
            Some(TRANSFER) => Some(TRANSFER),
            _ => None,
        };
        let date = |value: &Option<String>| filled(value.clone()).filter(|date| is_valid_date(date));
        let (mut from, mut to) = (date(&filter.from), date(&filter.to));
        // Rentang terbalik ditukar agar tetap menghasilkan sesuatu yang masuk akal.
        if let (Some(start), Some(end)) = (&from, &to)
            && start > end
        {
            std::mem::swap(&mut from, &mut to);
        }
        let is_active = q.is_some() || kind.is_some() || from.is_some() || to.is_some();

        Self { q, kind, from, to, is_active }
    }

    /// Nominal yang dicari bila `q` berupa angka, misalnya `150000`, `150.000`, atau `Rp 150.000`.
    fn amount(&self) -> Option<i64> {
        let text = self.q.as_deref()?;
        let text = text.strip_prefix("Rp").or_else(|| text.strip_prefix("rp")).unwrap_or(text);
        let digits: String = text.chars().filter(|c| !matches!(c, '.' | ',' | ' ')).collect();
        (!digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit()))
            .then(|| digits.parse().ok())
            .flatten()
    }
}

/// Riwayat transaksi user dengan filter pencarian, dipecah per halaman (`?page=..`).
/// Link halaman membawa query string yang sedang aktif, jadi filter tetap terpasang.
pub async fn search_transactions(
    user: &User,
    active: Option<i64>,
    search: &Search,
    books: &[CashbookSummary],
    per_page: u64,
) -> laravel::Result<Paginator<TransactionView>> {
    let names = cashbook_names(books);

    let text = search.q.as_deref().map(|q| {
        let matches = Transaction::category.contains(q) | Transaction::note.contains(q);
        match search.amount() {
            Some(amount) => matches | Transaction::amount.eq(amount),
            None => matches,
        }
    });

    let page = user
        .transactions()
        .filter(active.map(|id| Transaction::cashbook_id.eq(id)))
        .filter(search.kind.map(|kind| match kind {
            TRANSFER => Transaction::transfer_id.is_not_null(),
            kind => Transaction::kind.eq(kind) & Transaction::transfer_id.is_null(),
        }))
        .filter(search.from.as_deref().map(|from| Transaction::date.ge(from)))
        .filter(search.to.as_deref().map(|to| Transaction::date.le(to)))
        .filter(text)
        .latest(Transaction::date)
        .latest(Transaction::id)
        .paginate(per_page)
        .await?;

    // Link relatif (`/?..&page=2`) agar tetap benar di balik reverse proxy.
    Ok(page
        .on_each_side(1)
        .with_path("/")
        .with_query_string()
        .map(|transaction| to_view(transaction, &names)))
}

/// Query string `?cashbook_id=...` untuk dashboard dan API. Nilai yang tidak valid
/// (misalnya `?cashbook_id=abc`) dianggap tidak ada, sehingga menampilkan semua buku kas.
#[laravel::query]
pub struct CashbookFilter {
    pub cashbook_id: Option<i64>,
}

/// Buku kas aktif: hanya diterima bila memang milik user.
pub fn active_cashbook(cashbook_id: Option<i64>, books: &[CashbookSummary]) -> Option<i64> {
    cashbook_id.filter(|id| books.iter().any(|book| book.id == *id))
}
