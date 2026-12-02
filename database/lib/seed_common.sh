# Fungsi bersama untuk seed_dummy.sh dan seed_add.sh. Jangan dijalankan langsung.
#
# Data transaksi dibuat deterministik dari CRC32(user:tanggal:urutan), jadi tanggal yang sama
# untuk user yang sama selalu menghasilkan transaksi yang sama, siapa pun script pemanggilnya.

DB_HOST="${DB_HOST:-127.0.0.1}"
DB_PORT="${DB_PORT:-3306}"
DB_USER="${DB_USER:-root}"
DB_PASSWORD="${DB_PASSWORD:-}"
DB_DATABASE="${DB_DATABASE:-labs_lararust}"

DEMO_PER_DAY="${DEMO_PER_DAY:-100}"    # transaksi per hari untuk user demo (beban berat)
MIN_PER_DAY="${MIN_PER_DAY:-5}"        # transaksi per hari user biasa: MIN..MAX
MAX_PER_DAY="${MAX_PER_DAY:-20}"
CHUNK_DAYS="${CHUNK_DAYS:-30}"         # banyak hari per batch INSERT

# Hanya user dengan domain email ini yang dianggap user dummy dan diberi transaksi.
DUMMY_DOMAIN="kas.test"
DEMO_EMAIL="demo@$DUMMY_DOMAIN"

# Klien mysql: dari PATH, atau bawaan DBngin / Homebrew.
MYSQL_BIN="${MYSQL_BIN:-$(command -v mysql || true)}"
if [[ -z "$MYSQL_BIN" ]]; then
    for candidate in /Users/Shared/DBngin/mysql/*/bin/mysql /opt/homebrew/opt/mysql*/bin/mysql; do
        [[ -x "$candidate" ]] && MYSQL_BIN="$candidate"
    done
fi
[[ -x "$MYSQL_BIN" ]] || { echo "Klien mysql tidak ditemukan. Set MYSQL_BIN=/path/ke/mysql" >&2; exit 1; }

export MYSQL_PWD="$DB_PASSWORD"
SEED_STARTED=$(date +%s)

sql() { "$MYSQL_BIN" -h"$DB_HOST" -P"$DB_PORT" -u"$DB_USER" --batch --skip-column-names "$DB_DATABASE" "$@"; }

elapsed() { echo "$(( $(date +%s) - SEED_STARTED ))s"; }

max_of() {
    local result=$1 value
    for value in "$@"; do (( value > result )) && result=$value; done
    echo "$result"
}

# Validasi tanggal YYYY-MM-DD (format dicek di bash dulu, lalu kalendernya oleh MySQL).
valid_date() {
    [[ "$1" =~ ^[0-9]{4}-[0-9]{2}-[0-9]{2}$ ]] || return 1
    [[ "$(sql -e "SELECT DATE('$1') IS NOT NULL AND DATE_FORMAT(DATE('$1'), '%Y-%m-%d') = '$1'" 2>/dev/null)" == "1" ]]
}

require_tables() {
    local tables
    tables=$(sql -e "SELECT COUNT(*) FROM information_schema.tables
        WHERE table_schema = DATABASE() AND table_name IN ('users', 'cashbooks', 'transactions')")
    if [[ "$tables" != "3" ]]; then
        echo "Tabel belum lengkap di '$DB_DATABASE'. Jalankan aplikasi sekali (cargo run) untuk membuatnya." >&2
        exit 1
    fi
}

confirm() {
    [[ "${ASSUME_YES:-0}" == "1" ]] && return 0
    local answer
    read -r -p "$1 [y/N] " answer
    [[ "$answer" == "y" || "$answer" == "Y" ]] || { echo "Dibatalkan."; exit 1; }
}

# Tabel bantu _seed_seq berisi angka 0..SIZE-1.
create_seq() {
    local size=$1
    sql <<SQL
SET SESSION cte_max_recursion_depth = $size + 10;
DROP TABLE IF EXISTS _seed_seq;
CREATE TABLE _seed_seq (n INT NOT NULL PRIMARY KEY) ENGINE=InnoDB;
INSERT INTO _seed_seq
WITH RECURSIVE s (n) AS (SELECT 0 UNION ALL SELECT n + 1 FROM s WHERE n < $size - 1)
SELECT n FROM s;
SQL
}

# Tabel bantu _seed_days: setiap tanggal dari FROM sampai TO (inklusif), urut naik.
# Mengisi variabel SEED_DAY_COUNT.
create_days() {
    local from=$1 to=$2
    SEED_DAY_COUNT=$(sql -e "SELECT DATEDIFF('$to', '$from') + 1")
    sql <<SQL
DROP TABLE IF EXISTS _seed_days;
CREATE TABLE _seed_days (
    idx INT NOT NULL PRIMARY KEY,
    dt CHAR(10) NOT NULL,
    weekday TINYINT NOT NULL
) ENGINE=InnoDB;
INSERT INTO _seed_days
SELECT n, DATE_FORMAT(DATE('$from') + INTERVAL n DAY, '%Y-%m-%d'), WEEKDAY(DATE('$from') + INTERVAL n DAY)
FROM _seed_seq WHERE n < $SEED_DAY_COUNT;
SQL
}

# Tabel bantu _seed_users dan _seed_cb untuk semua user dummy yang punya buku kas.
create_user_maps() {
    sql <<SQL
DROP TABLE IF EXISTS _seed_cb;
CREATE TABLE _seed_cb (
    user_id BIGINT NOT NULL,
    ord INT NOT NULL,
    cashbook_id BIGINT NOT NULL,
    PRIMARY KEY (user_id, ord)
) ENGINE=InnoDB;
INSERT INTO _seed_cb
SELECT c.user_id, ROW_NUMBER() OVER (PARTITION BY c.user_id ORDER BY c.id) - 1, c.id
FROM cashbooks c
JOIN users u ON u.id = c.user_id
WHERE u.email LIKE '%@$DUMMY_DOMAIN';

DROP TABLE IF EXISTS _seed_users;
CREATE TABLE _seed_users (
    id BIGINT NOT NULL PRIMARY KEY,
    cb_count INT NOT NULL,
    is_demo TINYINT NOT NULL
) ENGINE=InnoDB;
INSERT INTO _seed_users
SELECT cb.user_id, COUNT(*), MAX(u.email = '$DEMO_EMAIL')
FROM _seed_cb cb
JOIN users u ON u.id = cb.user_id
GROUP BY cb.user_id;
SQL
}

# Mengisi transaksi untuk semua tanggal di _seed_days, per batch CHUNK_DAYS hari,
# dari tanggal paling lama ke paling baru.
insert_transactions() {
    local span=$((MAX_PER_DAY - MIN_PER_DAY + 1)) start=0 end range
    while (( start < SEED_DAY_COUNT )); do
        end=$(( start + CHUNK_DAYS - 1 )); (( end >= SEED_DAY_COUNT )) && end=$(( SEED_DAY_COUNT - 1 ))
        range=$(sql <<SQL
SET SESSION FOREIGN_KEY_CHECKS = 0, SESSION UNIQUE_CHECKS = 0;
INSERT INTO transactions (user_id, cashbook_id, date, type, category, note, amount, created_at)
SELECT
    x.user_id,
    cb.cashbook_id,
    x.dt,
    x.type,
    IF(x.type = 'income',
        ELT(1 + CRC32(CONCAT(x.k, ':cat')) % 6,
            'Penjualan', 'Gaji', 'Bonus', 'Piutang Diterima', 'Investasi', 'Lain-lain'),
        ELT(1 + CRC32(CONCAT(x.k, ':cat')) % 13,
            'Makan & Minum', 'Transportasi', 'Belanja', 'Listrik', 'Air', 'Internet', 'Pulsa',
            'Sewa', 'Gaji Karyawan', 'Bahan Baku', 'Pemeliharaan', 'Pajak', 'Lain-lain')),
    CASE CRC32(CONCAT(x.k, ':note')) % 5
        WHEN 0 THEN NULL
        WHEN 1 THEN NULL
        WHEN 2 THEN CONCAT('INV-', REPLACE(x.dt, '-', ''), '-', LPAD(x.n + 1, 3, '0'))
        WHEN 3 THEN ELT(1 + CRC32(CONCAT(x.k, ':nt')) % 5, 'Pembayaran tunai', 'Transfer bank',
            'Bayar via QRIS', 'Titip ke kasir', 'Sesuai nota')
        ELSE CONCAT('Transaksi ke-', x.n + 1, ' tanggal ', x.dt)
    END,
    IF(x.type = 'income',
        (10 + CRC32(CONCAT(x.k, ':amt')) % 491) * 10000,   -- Rp 100.000 - Rp 5.000.000
        (1 + CRC32(CONCAT(x.k, ':amt')) % 300) * 5000),    -- Rp 5.000 - Rp 1.500.000
    TIMESTAMP(x.dt, SEC_TO_TIME(7 * 3600 + CRC32(CONCAT(x.k, ':time')) % (14 * 3600)))
FROM (
    SELECT
        u.id AS user_id,
        u.cb_count,
        d.dt,
        s.n,
        CONCAT_WS(':', u.id, d.dt, s.n) AS k,
        IF(CRC32(CONCAT_WS(':', u.id, d.dt, s.n, 'type')) % 100 < 30, 'income', 'expense') AS type
    FROM _seed_users u
    JOIN _seed_days d ON d.idx BETWEEN $start AND $end
    JOIN _seed_seq s ON s.n < IF(u.is_demo,
        $DEMO_PER_DAY,
        -- Akhir pekan lebih sepi (sekitar 60%).
        GREATEST(1, ROUND(($MIN_PER_DAY + CRC32(CONCAT_WS(':', u.id, d.dt)) % $span)
            * IF(d.weekday >= 5, 0.6, 1))))
) x
JOIN _seed_cb cb
    ON cb.user_id = x.user_id
    AND cb.ord = CRC32(CONCAT(x.k, ':cb')) % x.cb_count
ORDER BY x.dt, x.user_id, x.n;
SELECT CONCAT(MIN(dt), ' s/d ', MAX(dt)) FROM _seed_days WHERE idx BETWEEN $start AND $end;
SQL
)
        echo "    $range selesai ($(elapsed))"
        start=$(( end + 1 ))
    done
}

cleanup_helpers() {
    sql <<'SQL'
DROP TABLE IF EXISTS _seed_seq, _seed_days, _seed_cb, _seed_users;
ANALYZE TABLE users, cashbooks, transactions;
SQL
}

# Ringkasan jumlah transaksi per tahun.
print_summary() {
    echo
    sql --table --column-names <<SQL
SELECT
    LEFT(t.date, 4) AS tahun,
    COUNT(*) AS transaksi,
    SUM(u.email = '$DEMO_EMAIL') AS transaksi_demo,
    MIN(t.date) AS dari,
    MAX(t.date) AS sampai
FROM transactions t
JOIN users u ON u.id = t.user_id
GROUP BY tahun WITH ROLLUP;
SQL
}
