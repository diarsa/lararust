# kas-multibuku

Aplikasi pencatatan keuangan multi-buku-kas dengan login & register, dibangun dengan
[`laravel-rust` 0.1.1](https://docs.rs/laravel-rust/0.1.1/laravel/) dan MySQL 8.

## Prasyarat

- Rust **1.99 atau lebih baru** (syarat `rust-version` dari `laravel-rust` 0.1.1, edition 2024).
- MySQL **8.0.16 atau lebih baru** (untuk `CHECK` constraint), dengan database yang sudah dibuat:
  `CREATE DATABASE labs_lararust CHARACTER SET utf8mb4;`

## Menjalankan

```bash
cp .env.example .env
cargo run -- key:generate   # mengisi APP_KEY di .env
cargo run                    # serve di http://127.0.0.1:8000
```

Koneksi diatur lewat `DATABASE_URL` di `.env`, default
`mysql://root@127.0.0.1:3306/labs_lararust`. Tabel `users`, `cashbooks`, dan `transactions`
dibuat otomatis saat aplikasi boot (`CREATE TABLE IF NOT EXISTS`, lihat `src/database.rs`).

## Transfer antar kas

Transfer dicatat di tabel `transfers` dan sebagai dua transaksi yang terhubung lewat
`transactions.transfer_id`: "Transfer Keluar" (pengeluaran) di buku kas asal dan "Transfer Masuk"
(pemasukan) di buku kas tujuan. Aturannya:

- Transfer mengubah saldo masing-masing buku kas, tetapi **tidak** dihitung sebagai pemasukan
  atau pengeluaran, jadi total "Semua Buku Kas" tidak berubah.
- Saldo buku kas asal harus cukup; asal dan tujuan harus berbeda dan milik user yang sama.
- Sisi transfer tidak bisa diedit satu per satu. Menghapus salah satu sisi menghapus kedua sisi
  beserta transfernya, dan menghapus buku kas ikut menghapus transfer yang melibatkannya.

## Laporan & cetak

`/laporan` menampilkan laporan per periode (bawaan: awal bulan ini s/d hari ini, WIB) untuk satu
atau semua buku kas: saldo awal, pemasukan, pengeluaran, saldo akhir, rekap per kategori, dan
rincian transaksi dengan saldo berjalan, plus kolom tanda tangan. Tombol **Cetak** memakai
tampilan cetak A4 (kontrol dan header disembunyikan). Halaman cetak dibatasi 1.000 baris;
ringkasan tetap menghitung semuanya. **Unduh CSV** memuat semua baris, dipisah `;` dengan BOM
UTF-8 agar langsung terbaca Excel berbahasa Indonesia.

## Pencarian riwayat

Semua parameter opsional dan bisa digabung; nilai yang tidak valid diabaikan.

| Parameter | Keterangan |
| --- | --- |
| `q` | Teks di kategori atau keterangan (tidak peka huruf besar/kecil). Bila berupa angka, misalnya `150000` atau `Rp 150.000`, juga mencocokkan nominal persis. |
| `kind` | `income` atau `expense` (tanpa transfer), atau `transfer` |
| `from`, `to` | Rentang tanggal `YYYY-MM-DD` (inklusif) |
| `page` | Nomor halaman; link halaman otomatis membawa filter yang aktif |

## Data dummy untuk uji performa

```bash
cargo run                         # sekali saja, untuk membuat tabel
./database/seed_dummy.sh          # MENGOSONGKAN tabel lalu mengisi data 2 tahun terakhir
```

Default: 100 user, 402 buku kas, sekitar 873 ribu transaksi selama 730 hari terakhir
(selesai sekitar 12 detik). User demo `demo@kas.test` mendapat 100 transaksi per hari
(73.000 transaksi) sebagai beban terberat; user lain `user0002@kas.test` s/d
`user0100@kas.test` mendapat 5-20 per hari. Semua password: `password`.

Data dibuat deterministik, jadi hasil benchmark antar percobaan bisa dibandingkan. Ukuran bisa
diatur lewat variabel lingkungan, misalnya
`SEED_USERS=500 DEMO_PER_DAY=300 ./database/seed_dummy.sh -y`
(lihat bagian atas script untuk daftar lengkapnya).

### Menambah data periode lain

`seed_add.sh` menambah transaksi untuk user dummy (`@kas.test`) yang sudah ada **tanpa**
menghapus data lain:

```bash
./database/seed_add.sh 2020                                # tahun 2020 (sekitar 438 ribu transaksi)
./database/seed_add.sh 2018 2020                           # 2018-01-01 s/d 2020-12-31
./database/seed_add.sh --from 2020-03-01 --to 2020-06-30   # rentang tanggal bebas
./database/seed_add.sh 2020 --replace                      # hapus periode itu dulu, lalu isi ulang
```

Periode yang sudah berisi transaksi user dummy ditolak agar data tidak dobel, kecuali memakai
`--replace`. Hasilnya juga deterministik: mengisi ulang periode yang sama menghasilkan data
yang sama persis. Fungsi bersama kedua script ada di `database/lib/seed_common.sh`.

## Rute

| Metode | Path | Keterangan |
| --- | --- | --- |
| GET/POST | `/register` | Daftar akun, otomatis membuat buku kas "Kas Utama" |
| GET/POST | `/login` | Login (password diverifikasi dengan `laravel::hash`) |
| POST | `/logout` | Logout |
| GET | `/?cashbook_id=..&q=..&kind=..&from=..&to=..&page=..` | Dashboard (wajib login) dengan riwayat yang bisa dicari, 25 per halaman |
| POST | `/cashbooks` | Tambah buku kas |
| POST | `/cashbooks/{id}/delete` | Hapus buku kas beserta transaksinya |
| POST | `/transactions` | Simpan transaksi |
| GET | `/transactions/{id}/edit?back=..` | Form edit transaksi; `back` = alamat riwayat untuk kembali |
| POST | `/transactions/{id}/update` | Simpan perubahan transaksi |
| POST | `/transactions/{id}/delete` | Hapus transaksi (untuk sisi transfer: kedua sisi ikut terhapus) |
| POST | `/transfers` | Transfer antar buku kas |
| GET | `/laporan?cashbook_id=..&from=..&to=..` | Laporan kas siap cetak |
| GET | `/laporan/csv?cashbook_id=..&from=..&to=..` | Unduh laporan sebagai CSV |
| GET | `/api/summary?cashbook_id=..` | Ringkasan JSON (memakai sesi login yang sama) |
