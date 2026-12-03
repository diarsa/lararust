//! Pembuatan skema MySQL saat aplikasi berjalan.
//!
//! Catatan tipe kolom untuk `laravel-rust` di MySQL:
//! - `id` dan kunci asing memakai `BIGINT` (signed) agar terbaca sebagai `i64`.
//! - `created_at` memakai `TIMESTAMP` agar terbaca sebagai `laravel::time::Timestamp`.
//! - `transactions.date` tetap teks `YYYY-MM-DD` (`CHAR(10)`) karena model memakai `String`;
//!   urutan teksnya sama dengan urutan tanggal, jadi tetap bisa dipakai indeks dan `ORDER BY`.
//!
//! MySQL tidak mendukung `CREATE INDEX IF NOT EXISTS`, jadi indeks ditulis di dalam `CREATE TABLE`,
//! dan indeks yang ditambahkan belakangan dicek lewat `information_schema` sebelum `ALTER TABLE`.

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
            transfer_id BIGINT NULL,
            created_at TIMESTAMP NOT NULL DEFAULT CURRENT_TIMESTAMP,
            KEY transactions_user_cashbook_date_index (user_id, cashbook_id, date),
            KEY transactions_user_date_index (user_id, date),
            KEY transactions_transfer_id_index (transfer_id),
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

    // Transfer antar kas. Kedua transaksinya menunjuk ke sini lewat `transactions.transfer_id`;
    // aplikasi menghapus kedua sisi bersama transfernya dalam satu transaksi database.
    db::query!(
        "CREATE TABLE IF NOT EXISTS transfers (
            id BIGINT NOT NULL AUTO_INCREMENT PRIMARY KEY,
            user_id BIGINT NOT NULL,
            from_cashbook_id BIGINT NOT NULL,
            to_cashbook_id BIGINT NOT NULL,
            date CHAR(10) NOT NULL,
            amount BIGINT NOT NULL,
            note VARCHAR(255) NULL,
            created_at TIMESTAMP NOT NULL DEFAULT CURRENT_TIMESTAMP,
            KEY transfers_user_date_index (user_id, date),
            CONSTRAINT transfers_amount_check CHECK (amount > 0),
            CONSTRAINT transfers_user_id_foreign FOREIGN KEY (user_id)
                REFERENCES users (id) ON DELETE CASCADE,
            CONSTRAINT transfers_from_cashbook_id_foreign FOREIGN KEY (from_cashbook_id)
                REFERENCES cashbooks (id) ON DELETE CASCADE,
            CONSTRAINT transfers_to_cashbook_id_foreign FOREIGN KEY (to_cashbook_id)
                REFERENCES cashbooks (id) ON DELETE CASCADE
        ) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci"
    )
    .statement()
    .await?;

    ensure_user_date_index().await?;
    ensure_transfer_id_column().await?;

    Ok(())
}

/// Kolom `transactions.transfer_id` untuk tabel yang dibuat sebelum fitur transfer ada.
/// Kolom NULL di akhir tabel ditambahkan instan oleh MySQL 8; indeksnya butuh beberapa detik
/// pada tabel besar. Tanpa foreign key, supaya tidak perlu menyalin ulang tabel yang besar.
async fn ensure_transfer_id_column() -> laravel::Result<()> {
    let exists: Option<i64> = db::query!(
        "SELECT COUNT(*) FROM information_schema.columns
        WHERE table_schema = DATABASE()
            AND table_name = 'transactions'
            AND column_name = 'transfer_id'"
    )
    .scalar()
    .await?;

    if exists.unwrap_or(0) == 0 {
        db::query!(
            "ALTER TABLE transactions
                ADD COLUMN transfer_id BIGINT NULL AFTER amount,
                ADD INDEX transactions_transfer_id_index (transfer_id)"
        )
        .statement()
        .await?;
    }

    Ok(())
}

/// Indeks `(user_id, date)` untuk riwayat berhalaman di semua buku kas: MySQL cukup membaca
/// indeks dari tanggal terbaru dan berhenti setelah satu halaman, tanpa mengurutkan semua
/// transaksi user. Tabel yang dibuat sebelum indeks ini ada akan ditambahkan sekali saat boot
/// (pada tabel besar butuh beberapa detik).
async fn ensure_user_date_index() -> laravel::Result<()> {
    let exists: Option<i64> = db::query!(
        "SELECT COUNT(*) FROM information_schema.statistics
        WHERE table_schema = DATABASE()
            AND table_name = 'transactions'
            AND index_name = 'transactions_user_date_index'"
    )
    .scalar()
    .await?;

    if exists.unwrap_or(0) == 0 {
        db::query!("ALTER TABLE transactions ADD INDEX transactions_user_date_index (user_id, date)")
            .statement()
            .await?;
    }

    Ok(())
}
