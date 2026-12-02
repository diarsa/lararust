//! Perhitungan saldo per buku kas dan daftar transaksi terbaru, dipakai dashboard dan API.

use std::collections::HashMap;

use laravel::db;
use serde::Serialize;

use crate::models::{INCOME, Transaction, User};
use crate::support::{rupiah, tanggal};

/// Satu baris hasil query agregat per buku kas.
#[derive(db::FromRow)]
struct CashbookRow {
    id: i64,
    name: String,
    description: Option<String>,
    income: i64,
    expense: i64,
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
    pub income_display: String,
    pub expense_display: String,
    pub balance_display: String,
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
}

/// Saldo setiap buku kas milik user, dihitung dengan satu query agregat `laravel::db`.
pub async fn cashbooks_for(user_id: i64) -> laravel::Result<Vec<CashbookSummary>> {
    let rows: Vec<CashbookRow> = db::query!(
        "SELECT
            c.id AS id,
            c.name AS name,
            c.description AS description,
            COALESCE(SUM(CASE WHEN t.type = 'income' THEN t.amount ELSE 0 END), 0) AS income,
            COALESCE(SUM(CASE WHEN t.type = 'expense' THEN t.amount ELSE 0 END), 0) AS expense,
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
            let balance = row.income - row.expense;
            CashbookSummary {
                id: row.id,
                name: row.name,
                description: row.description,
                income: row.income,
                expense: row.expense,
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
    let balance = income - expense;
    let label = match (active, selected.first()) {
        (Some(_), Some(book)) => book.name.clone(),
        _ => "Semua Buku Kas".to_owned(),
    };

    Totals {
        label,
        income,
        expense,
        balance,
        income_display: rupiah(income),
        expense_display: rupiah(expense),
        balance_display: rupiah(balance),
    }
}

/// Transaksi terbaru milik user, opsional hanya dari satu buku kas.
pub async fn recent_transactions(
    user: &User,
    active: Option<i64>,
    books: &[CashbookSummary],
    limit: u64,
) -> laravel::Result<Vec<TransactionView>> {
    let names: HashMap<i64, &str> = books.iter().map(|book| (book.id, book.name.as_str())).collect();

    let transactions = user
        .transactions()
        .filter(active.map(|id| Transaction::cashbook_id.eq(id)))
        .latest(Transaction::date)
        .latest(Transaction::id)
        .limit(limit)
        .get()
        .await?;

    Ok(transactions
        .into_iter()
        .map(|transaction| {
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
            }
        })
        .collect())
}

/// Query string `?cashbook_id=...` untuk dashboard dan API. Nilai yang tidak valid
/// (misalnya `?cashbook_id=abc`) dianggap tidak ada, sehingga menampilkan semua buku kas.
#[laravel::query]
pub struct CashbookFilter {
    pub cashbook_id: Option<i64>,
}

/// Buku kas aktif: hanya diterima bila memang milik user.
pub fn active_cashbook(filter: &CashbookFilter, books: &[CashbookSummary]) -> Option<i64> {
    filter
        .cashbook_id
        .filter(|id| books.iter().any(|book| book.id == *id))
}
