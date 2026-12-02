#!/usr/bin/env bash
# MENAMBAH transaksi dummy untuk periode tertentu (misalnya tahun 2020) tanpa menghapus data lain.
#
# Transaksi dibuat untuk user dummy (@kas.test) beserta buku kas mereka yang sudah ada, jadi
# jalankan ./database/seed_dummy.sh lebih dulu. User yang daftar sendiri tidak ikut diisi.
#
# Pemakaian:
#   ./database/seed_add.sh 2020                          # satu tahun penuh
#   ./database/seed_add.sh 2018 2020                     # beberapa tahun: 2018-01-01 s/d 2020-12-31
#   ./database/seed_add.sh --from 2020-03-01 --to 2020-06-30
#
# Opsi:
#   --replace   hapus dulu transaksi user dummy di periode itu, lalu isi ulang
#   -y          tanpa konfirmasi
#
# Periode yang sudah berisi transaksi user dummy ditolak (agar data tidak dobel) kecuali
# memakai --replace. Tanggal setelah hari ini dipotong sampai hari ini.
# Besaran data bisa diatur seperti seed_dummy.sh, misalnya DEMO_PER_DAY=300.
set -euo pipefail

source "$(dirname "$0")/lib/seed_common.sh"

# Menampilkan blok komentar di awal file ini sebagai bantuan.
usage() { awk 'NR == 1 { next } /^#/ { sub(/^# ?/, ""); print; next } { exit }' "$0"; exit "${1:-0}"; }

FROM_DATE="" TO_DATE="" REPLACE=0 YEARS=()
while (( $# > 0 )); do
    case "$1" in
        --from) FROM_DATE="${2:-}"; shift 2 ;;
        --to) TO_DATE="${2:-}"; shift 2 ;;
        --replace) REPLACE=1; shift ;;
        -y) ASSUME_YES=1; shift ;;
        -h|--help) usage ;;
        [0-9][0-9][0-9][0-9]) YEARS+=("$1"); shift ;;
        *) echo "Argumen tidak dikenal: $1" >&2; usage 1 ;;
    esac
done

if (( ${#YEARS[@]} > 0 )); then
    [[ -z "$FROM_DATE$TO_DATE" ]] || { echo "Pilih salah satu: tahun ATAU --from/--to." >&2; exit 1; }
    (( ${#YEARS[@]} <= 2 )) || { echo "Maksimal dua tahun: awal dan akhir." >&2; exit 1; }
    FROM_DATE="${YEARS[0]}-01-01"
    TO_DATE="${YEARS[${#YEARS[@]} - 1]}-12-31"
fi
[[ -n "$FROM_DATE" && -n "$TO_DATE" ]] || usage 1

require_tables
valid_date "$FROM_DATE" || { echo "Tanggal awal tidak valid: $FROM_DATE (format YYYY-MM-DD)" >&2; exit 1; }
valid_date "$TO_DATE" || { echo "Tanggal akhir tidak valid: $TO_DATE (format YYYY-MM-DD)" >&2; exit 1; }

TODAY=$(sql -e "SELECT CURDATE()")
[[ "$FROM_DATE" > "$TODAY" ]] && { echo "Tanggal awal $FROM_DATE ada di masa depan." >&2; exit 1; }
[[ "$TO_DATE" > "$TODAY" ]] && { echo "Tanggal akhir dipotong menjadi hari ini ($TODAY)."; TO_DATE="$TODAY"; }
[[ "$FROM_DATE" > "$TO_DATE" ]] && { echo "Tanggal awal setelah tanggal akhir." >&2; exit 1; }

DUMMY_USERS=$(sql -e "SELECT COUNT(DISTINCT u.id) FROM users u JOIN cashbooks c ON c.user_id = u.id
    WHERE u.email LIKE '%@$DUMMY_DOMAIN'")
if (( DUMMY_USERS == 0 )); then
    echo "Belum ada user dummy (@$DUMMY_DOMAIN). Jalankan ./database/seed_dummy.sh lebih dulu." >&2
    exit 1
fi

EXISTING=$(sql -e "SELECT COUNT(*) FROM transactions t JOIN users u ON u.id = t.user_id
    WHERE u.email LIKE '%@$DUMMY_DOMAIN' AND t.date BETWEEN '$FROM_DATE' AND '$TO_DATE'")
if (( EXISTING > 0 && REPLACE == 0 )); then
    echo "Periode $FROM_DATE s/d $TO_DATE sudah berisi $EXISTING transaksi user dummy." >&2
    echo "Pakai --replace untuk menghapus lalu mengisi ulang periode itu." >&2
    exit 1
fi

if (( EXISTING > 0 )); then
    confirm "Hapus $EXISTING transaksi user dummy di $FROM_DATE s/d $TO_DATE lalu isi ulang untuk $DUMMY_USERS user?"
else
    confirm "Tambah transaksi $FROM_DATE s/d $TO_DATE untuk $DUMMY_USERS user dummy?"
fi

if (( EXISTING > 0 )); then
    echo "==> Menghapus $EXISTING transaksi lama di periode itu"
    sql -e "DELETE t FROM transactions t JOIN users u ON u.id = t.user_id
        WHERE u.email LIKE '%@$DUMMY_DOMAIN' AND t.date BETWEEN '$FROM_DATE' AND '$TO_DATE'"
fi

echo "==> Menyiapkan tabel bantu"
DAYS=$(sql -e "SELECT DATEDIFF('$TO_DATE', '$FROM_DATE') + 1")
create_seq "$(max_of 10000 "$DAYS" "$DEMO_PER_DAY" "$MAX_PER_DAY")"
create_days "$FROM_DATE" "$TO_DATE"
create_user_maps

# Akun dan buku kas dummy dibuat "lebih awal" agar tidak lebih baru dari transaksinya.
sql <<SQL
UPDATE users SET created_at = LEAST(created_at, TIMESTAMP(DATE('$FROM_DATE') - INTERVAL 1 DAY, '08:00:00'))
WHERE email LIKE '%@$DUMMY_DOMAIN';
UPDATE cashbooks c JOIN users u ON u.id = c.user_id
SET c.created_at = LEAST(c.created_at, TIMESTAMP(DATE('$FROM_DATE') - INTERVAL 1 DAY, '08:00:00'))
WHERE u.email LIKE '%@$DUMMY_DOMAIN';
SQL

echo "==> Menambah transaksi $FROM_DATE s/d $TO_DATE ($DAYS hari, batch $CHUNK_DAYS hari)"
insert_transactions

echo "==> Membersihkan tabel bantu dan memperbarui statistik indeks"
cleanup_helpers > /dev/null
print_summary
echo "Selesai dalam $(elapsed)."
