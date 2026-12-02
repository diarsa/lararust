#!/usr/bin/env bash
# Mengisi database MySQL dengan data dummy N hari terakhir (default 730 hari = 2 tahun)
# untuk menguji performa aplikasi.
#
# PERINGATAN: script ini MENGOSONGKAN tabel users, cashbooks, dan transactions.
# Untuk MENAMBAH data periode lain tanpa menghapus, pakai ./database/seed_add.sh.
#
# Pemakaian (tabel harus sudah dibuat: jalankan aplikasi sekali dengan `cargo run`):
#   ./database/seed_dummy.sh            # minta konfirmasi
#   ./database/seed_dummy.sh -y         # tanpa konfirmasi
#
# Semua nilai bisa diubah lewat variabel lingkungan, misalnya:
#   SEED_USERS=500 DEMO_PER_DAY=300 ./database/seed_dummy.sh -y
#
# Data dibuat deterministik (pseudo-acak dari CRC32), jadi setiap kali dijalankan
# hasilnya sama persis. Ini membuat hasil benchmark antar percobaan bisa dibandingkan.
set -euo pipefail

SEED_DAYS="${SEED_DAYS:-730}"          # rentang data: 730 hari terakhir (termasuk hari ini)
SEED_USERS="${SEED_USERS:-100}"        # jumlah user, termasuk user demo (id 1)
SEED_PASSWORD="${SEED_PASSWORD:-password}"

source "$(dirname "$0")/lib/seed_common.sh"

[[ "${1:-}" == "-y" ]] && ASSUME_YES=1
require_tables
confirm "Semua data di '$DB_DATABASE' (users, cashbooks, transactions) akan DIHAPUS. Lanjut?"

# Hash bcrypt `$2y$` (format yang dipakai laravel::hash), dibuat sekali untuk semua user.
HASH=$(htpasswd -bnBC 12 "" "$SEED_PASSWORD" | tr -d ':\n')
[[ "$HASH" == '$2y$'* ]] || { echo "Gagal membuat hash bcrypt dengan htpasswd." >&2; exit 1; }

FROM_DATE=$(sql -e "SELECT CURDATE() - INTERVAL $((SEED_DAYS - 1)) DAY")
TO_DATE=$(sql -e "SELECT CURDATE()")

echo "==> Mengosongkan tabel dan menyiapkan tabel bantu"
sql <<'SQL'
SET FOREIGN_KEY_CHECKS = 0;
TRUNCATE TABLE transactions;
TRUNCATE TABLE cashbooks;
TRUNCATE TABLE users;
SET FOREIGN_KEY_CHECKS = 1;
SQL
create_seq "$(max_of 10000 "$SEED_USERS" "$SEED_DAYS" "$DEMO_PER_DAY" "$MAX_PER_DAY")"

echo "==> Membuat $SEED_USERS user (password: $SEED_PASSWORD)"
sql <<SQL
INSERT INTO users (id, name, email, password_hash, created_at)
SELECT
    n + 1,
    IF(n = 0, 'Demo Kas',
        CONCAT(
            ELT(1 + n % 20, 'Andi', 'Budi', 'Citra', 'Dewi', 'Eko', 'Fitri', 'Gilang', 'Hana', 'Indra', 'Joko',
                'Kartika', 'Lestari', 'Made', 'Nur', 'Oki', 'Putri', 'Rizki', 'Sari', 'Taufik', 'Wulan'),
            ' ',
            ELT(1 + (n DIV 20) % 15, 'Santoso', 'Wijaya', 'Saputra', 'Pratama', 'Hidayat', 'Kusuma', 'Nugroho',
                'Setiawan', 'Lubis', 'Siregar', 'Halim', 'Gunawan', 'Utomo', 'Wibowo', 'Purnomo'))),
    IF(n = 0, '$DEMO_EMAIL', CONCAT('user', LPAD(n + 1, 4, '0'), '@$DUMMY_DOMAIN')),
    '$HASH',
    TIMESTAMP(DATE('$FROM_DATE') - INTERVAL 1 DAY, '08:00:00')
FROM _seed_seq
WHERE n < $SEED_USERS;
SQL

echo "==> Membuat buku kas (demo: 6, user lain: 2-6)"
sql <<'SQL'
INSERT INTO cashbooks (user_id, name, description, created_at)
SELECT
    u.id,
    ELT(s.n + 1, 'Kas Utama', 'Bank BCA', 'Bank Mandiri', 'GoPay', 'Kas Kecil', 'Tabungan'),
    ELT(s.n + 1, 'Buku kas default', 'Rekening operasional', 'Rekening gaji', 'Dompet digital',
        'Pengeluaran harian', 'Dana cadangan'),
    u.created_at
FROM users u
JOIN _seed_seq s ON s.n < IF(u.id = 1, 6, 2 + (u.id * 7) % 5)
ORDER BY u.id, s.n;
SQL

create_days "$FROM_DATE" "$TO_DATE"
create_user_maps

echo "==> Membuat transaksi $FROM_DATE s/d $TO_DATE (batch $CHUNK_DAYS hari)"
insert_transactions

echo "==> Membersihkan tabel bantu dan memperbarui statistik indeks"
cleanup_helpers > /dev/null
print_summary
echo "Selesai dalam $(elapsed). Login: $DEMO_EMAIL / $SEED_PASSWORD"
