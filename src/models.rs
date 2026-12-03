//! Model `laravel::model` untuk tabel `users`, `cashbooks`, `transactions`, dan `transfers`.

use laravel::auth::{Authenticatable, RememberToken};
use laravel::hash::PasswordHash;
use laravel::model::{BelongsTo, HasMany, model};
use laravel::time::Timestamp;

/// Pengguna yang bisa login. `model::Users<User>` mencari user saat login lewat kolom `email`.
#[model(table = "users")]
#[derive(Authenticatable)]
pub struct User {
    pub id: i64,
    pub name: String,
    pub email: String,
    /// Hash bcrypt dari `laravel::hash`, disimpan di kolom `password_hash`.
    #[column("password_hash")]
    #[serde(skip)]
    pub password: PasswordHash,
    #[serde(skip)]
    pub remember_token: Option<RememberToken>,
    pub created_at: Timestamp,
    #[has_many]
    pub cashbooks: HasMany<Cashbook>,
    #[has_many]
    pub transactions: HasMany<Transaction>,
    #[has_many]
    pub transfers: HasMany<Transfer>,
}

/// Buku kas milik seorang user, seperti "Kas Tunai" atau "Bank BCA".
#[model(table = "cashbooks")]
pub struct Cashbook {
    pub id: i64,
    pub user_id: i64,
    pub name: String,
    pub description: Option<String>,
    pub created_at: Timestamp,
    #[belongs_to]
    pub user: BelongsTo<User>,
    #[has_many]
    pub transactions: HasMany<Transaction>,
}

/// Satu transaksi pemasukan (`income`) atau pengeluaran (`expense`) di sebuah buku kas.
#[model(table = "transactions")]
pub struct Transaction {
    pub id: i64,
    pub user_id: i64,
    pub cashbook_id: i64,
    /// Tanggal transaksi, format `YYYY-MM-DD`.
    pub date: String,
    /// `type` adalah kata kunci Rust, jadi field-nya `kind` dengan kolom `type`.
    #[column("type")]
    pub kind: String,
    pub category: String,
    pub note: Option<String>,
    pub amount: i64,
    /// Terisi bila transaksi ini salah satu sisi transfer antar kas (lihat [`Transfer`]).
    pub transfer_id: Option<i64>,
    pub created_at: Timestamp,
    #[belongs_to]
    pub user: BelongsTo<User>,
    #[belongs_to]
    pub cashbook: BelongsTo<Cashbook>,
}

/// Pemindahan dana dari satu buku kas ke buku kas lain milik user yang sama.
///
/// Setiap transfer dicatat sebagai dua transaksi yang saling terkait lewat `transfer_id`:
/// pengeluaran "Transfer Keluar" di buku kas asal dan pemasukan "Transfer Masuk" di tujuan.
/// Saldo masing-masing buku kas berubah, tetapi total semua buku kas tetap.
#[model(table = "transfers")]
pub struct Transfer {
    pub id: i64,
    pub user_id: i64,
    pub from_cashbook_id: i64,
    pub to_cashbook_id: i64,
    /// Tanggal transfer, format `YYYY-MM-DD`.
    pub date: String,
    pub amount: i64,
    pub note: Option<String>,
    pub created_at: Timestamp,
    #[belongs_to]
    pub user: BelongsTo<User>,
}

pub const INCOME: &str = "income";
pub const EXPENSE: &str = "expense";

/// Kategori untuk kedua sisi transaksi transfer.
pub const TRANSFER_OUT_CATEGORY: &str = "Transfer Keluar";
pub const TRANSFER_IN_CATEGORY: &str = "Transfer Masuk";
