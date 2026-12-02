//! Pembuatan skema MySQL saat aplikasi berjalan.
//!
//! Catatan tipe kolom untuk `laravel-rust` di MySQL:
//! - `id` dan kunci asing memakai `BIGINT` (signed) agar terbaca sebagai `i64`.
//! - `created_at` memakai `TIMESTAMP` agar terbaca sebagai `laravel::time::Timestamp`.
//! - `transactions.date` tetap teks `YYYY-MM-DD` (`CHAR(10)`) karena model memakai `String`;
//!   urutan teksnya sama dengan urutan tanggal, jadi tetap bisa dipakai indeks dan `ORDER BY`.
//!
//! MySQL tidak mendukung `CREATE INDEX IF NOT EXISTS`, jadi indeks ditulis di dalam `CREATE TABLE`.

use laravel::db;

/// Membuat tabel `users`, `cashbooks`, dan `transactions` bila belum ada.
pub async fn create_tables() -> laravel::Result<()> {
    // `remember_token` dibutuhkan oleh derive `Authenticatable` (fitur "ingat saya" dan logout).
    db::query!(
        "CREATE TABLE IF NOT EXISTS users (
            id BIGINT NOT NULL AUTO_INCREMENT PRIMARY KEY,
            name VARCHAR(100) NOT NULL,
            email VARCHAR(255) NOT NULL,
            password_hash VARCHAR(255) NOT NULL,
            remember_token VARCHAR(100) NULL,
            created_at TIMESTAMP NOT NULL DEFAULT CURRENT_TIMESTAMP,
            UNIQUE KEY users_email_unique (email)
        ) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci"
    )
    .statement()
    .await?;

    db::query!(
        "CREATE TABLE IF NOT EXISTS cashbooks (
            id BIGINT NOT NULL AUTO_INCREMENT PRIMARY KEY,
            user_id BIGINT NOT NULL,
            name VARCHAR(100) NOT NULL,
            description VARCHAR(255) NULL,
            created_at TIMESTAMP NOT NULL DEFAULT CURRENT_TIMESTAMP,
            KEY cashbooks_user_id_index (user_id),
            CONSTRAINT cashbooks_user_id_foreign FOREIGN KEY (user_id)
                REFERENCES users (id) ON DELETE CASCADE
        ) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci"
    )
    .statement()
    .await?;

    db::query!(
        "CREATE TABLE IF NOT EXISTS transactions (
            id BIGINT NOT NULL AUTO_INCREMENT PRIMARY KEY,
            user_id BIGINT NOT NULL,
            cashbook_id BIGINT NOT NULL,
            date CHAR(10) NOT NULL,
            type VARCHAR(10) NOT NULL,
            category VARCHAR(100) NOT NULL,
            note VARCHAR(255) NULL,
            amount BIGINT NOT NULL,
            created_at TIMESTAMP NOT NULL DEFAULT CURRENT_TIMESTAMP,
            KEY transactions_user_cashbook_date_index (user_id, cashbook_id, date),
            KEY transactions_cashbook_id_foreign (cashbook_id),
            CONSTRAINT transactions_type_check CHECK (type IN ('income', 'expense')),
            CONSTRAINT transactions_amount_check CHECK (amount > 0),
            CONSTRAINT transactions_user_id_foreign FOREIGN KEY (user_id)
                REFERENCES users (id) ON DELETE CASCADE,
            CONSTRAINT transactions_cashbook_id_foreign FOREIGN KEY (cashbook_id)
                REFERENCES cashbooks (id) ON DELETE CASCADE
        ) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci"
    )
    .statement()
    .await?;

    Ok(())
}
