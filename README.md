# Cron Nazuaf — Port Rust

Port Rust mandiri dari backend + scheduler `cron.nazuaf.com` (aslinya berjalan di Cloudflare Workers + D1), dengan frontend `original.html` yang disajikan apa adanya di `/`.

> **Catatan target deploy:** Port ini dirancang untuk **server mandiri** (VPS/VM/container Linux) dengan SQLite lokal dan scheduler Tokio in-process, **bukan** Cloudflare Workers.

> [!WARNING]
> **Jangan ekspos versi Axum ini ke publik.** Ini bukan yang melayani `cron.nazuaf.com` (yang live adalah versi Rust Cloudflare Worker, codebase terpisah). Audit keamanan 13 Desember 2026 menemukan versi ini belum aman untuk internet publik: registrasi terbuka tanpa rate limit atau kuota job, validasi URL job menerima `localhost`/IP privat/link-local (SSRF ke jaringan internal, termasuk lewat redirect), token reset password dicetak ke log, cookie sesi tanpa `Secure`, dan unit systemd contoh berjalan sebagai `root` tanpa hardening. Jalankan hanya untuk pemakaian pribadi dengan bind `127.0.0.1`. Jangan pasang tunnel, reverse proxy publik, atau bind `0.0.0.0` sebelum semua itu diperbaiki: blokir target privat/metadata dan periksa ulang redirect, rate limit + kuota, hentikan pencetakan token reset ke log, dan jalankan service sebagai user non-root dengan hardening systemd.

## Build & Jalankan

Pastikan toolchain Rust tersedia (`~/.cargo/bin`):

```bash
# Build release
~/.cargo/bin/cargo build --release

# Jalankan server
PORT=3000 ~/.cargo/bin/cargo run --release
```

Untuk build debug & unit test:

```bash
~/.cargo/bin/cargo build
~/.cargo/bin/cargo test
```

## Variabel Lingkungan (Environment Variables)

| Variabel | Default | Keterangan |
|---|---|---|
| `HOST` | `127.0.0.1` | Alamat bind HTTP server |
| `PORT` | `3000` | Port HTTP server |
| `DATABASE_URL` | `cron-nazuaf.db` | Path file SQLite (mendukung prefix `sqlite://` atau path biasa; fallback ke `DB_PATH`) |
| `DB_PATH` | `cron-nazuaf.db` | Alternatif path file SQLite bila `DATABASE_URL` tidak diset |

## Skema Database SQLite

Skema otomatis dibuat saat startup dengan `PRAGMA foreign_keys = ON` dan `journal_mode = WAL`. Semua timestamp disimpan dalam **Unix milliseconds** (`INTEGER`).

- `users(id TEXT PK, name TEXT, email TEXT UNIQUE, password_hash TEXT, password_salt TEXT, created_at INTEGER)`
  - Format hash password: **PBKDF2-HMAC-SHA-256**, **100.000 iterasi**, salt acak 16 byte, key 32 byte. `password_salt` (32 karakter hex) dan `password_hash` (64 karakter hex) disimpan di kolom terpisah.
- `sessions(id TEXT PK, user_id TEXT, created_at INTEGER, expires_at INTEGER)`
  - Token sesi acak 32 byte (64 karakter hex), disimpan di cookie `session` (`HttpOnly; SameSite=Lax; Path=/`).
- `jobs(id TEXT PK, user_id TEXT, title TEXT, url TEXT, schedule_json TEXT, save_history INTEGER, enabled INTEGER, next_run_at INTEGER NULL, last_run_at INTEGER NULL, last_status TEXT NULL, last_http_code INTEGER NULL, created_at INTEGER, updated_at INTEGER)`
- `executions(id TEXT PK, job_id TEXT, user_id TEXT, title TEXT, executed_at INTEGER, status TEXT, http_code INTEGER NULL, duration_ms INTEGER, message TEXT, response_headers TEXT)`
  - Hanya ditulis bila `save_history = 1`.
- `password_resets(id TEXT PK, user_id TEXT, token_hash TEXT, expires_at INTEGER, used INTEGER)`
  - Token reset disimpan sebagai SHA-256 hex digest, berlaku 1 jam, sekali pakai.

Hapus job akan menghapus seluruh `executions` terkait (cascade). Hapus akun akan menghapus seluruh `jobs`, `executions`, `sessions`, dan `password_resets` milik pengguna tersebut.

## Daftar Endpoint

Semua endpoint API berada di bawah `/api`, berformat JSON, dan mengembalikan error `{"error": "<pesan Indonesia>"}`.

| Method | Path | Keterangan |
|---|---|---|
| `GET` | `/` | Frontend SPA (`original.html` verbatim) |
| `POST` | `/api/auth/register` | Daftar akun baru + buat sesi |
| `POST` | `/api/auth/login` | Masuk + set cookie `session` |
| `POST` | `/api/auth/logout` | Hapus sesi + bersihkan cookie |
| `POST` | `/api/auth/forgot` | Buat token reset (jika email terdaftar) & cetak link ke stdout |
| `POST` | `/api/auth/reset` | Ubah password dengan token reset, cabut semua sesi |
| `GET` | `/api/me` | Profil pengguna + daftar job |
| `GET` | `/api/jobs` | Daftar job milik pengguna |
| `POST` | `/api/jobs` | Buat job baru + hitung `next_run_at` |
| `PATCH` | `/api/jobs/:id` | Update sebagian job (termasuk toggle `enabled` dan edit jadwal) |
| `DELETE` | `/api/jobs/:id` | Hapus job + riwayat eksekusinya |
| `POST` | `/api/jobs/:id/run` | Eksekusi GET URL sekarang, catat hasil & kembalikan `{status, http_code}` |
| `GET` | `/api/history` | Maksimal 100 riwayat eksekusi terbaru |
| `POST` | `/api/account/email` | Ganti email (verifikasi password saat ini) |
| `POST` | `/api/account/password` | Ganti password & akhiri semua sesi lain |
| `POST` | `/api/account/delete` | Hapus akun permanen (konfirmasi `HAPUS AKUN` + password saat ini) |

## Cara Uji Reset Password

Tidak ada SMTP terkonfigurasi. Untuk menguji alur reset password:

1. Kirim permintaan ke `POST /api/auth/forgot` dengan `{"email": "<email-terdaftar>"}` (atau lewat tombol **Lupa password?** di UI).
2. Baca output log server (`stdout`), akan tercetak baris:
   ```text
   [reset-password] user@example.com -> http://localhost:3000/?reset=<token>
   ```
3. Buka tautan tersebut di browser (atau kirim `POST /api/auth/reset` dengan `{token, newPassword, confirmPassword}`). Token berlaku 1 jam dan hanya bisa dipakai sekali.
