# kas-multibuku

Aplikasi pencatatan keuangan multi-buku-kas dengan login & register, dibangun dengan
[`laravel-rust` 0.1.1](https://docs.rs/laravel-rust/0.1.1/laravel/) dan SQLite.

## Prasyarat

- Rust **1.99 atau lebih baru** (syarat `rust-version` dari `laravel-rust` 0.1.1, edition 2024).

## Menjalankan

```bash
cp .env.example .env
cargo run -- key:generate   # mengisi APP_KEY di .env
cargo run                    # serve di http://127.0.0.1:8000
```

Tabel `users`, `cashbooks`, dan `transactions` dibuat otomatis saat aplikasi boot
(`CREATE TABLE IF NOT EXISTS`) di file `kas.sqlite`.

## Rute

| Metode | Path | Keterangan |
| --- | --- | --- |
| GET/POST | `/register` | Daftar akun, otomatis membuat buku kas "Kas Utama" |
| GET/POST | `/login` | Login (password diverifikasi dengan `laravel::hash`) |
| POST | `/logout` | Logout |
| GET | `/?cashbook_id=..` | Dashboard (wajib login) |
| POST | `/cashbooks` | Tambah buku kas |
| POST | `/cashbooks/{id}/delete` | Hapus buku kas beserta transaksinya |
| POST | `/transactions` | Simpan transaksi |
| POST | `/transactions/{id}/delete` | Hapus transaksi |
| GET | `/api/summary?cashbook_id=..` | Ringkasan JSON (memakai sesi login yang sama) |
