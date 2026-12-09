# Analisa cron.nazuaf.com — untuk porting ke Rust

Sumber: `original.html` (35.270 byte, diunduh 9 Des 2026 16:44 WIB), `original.js` (26.763 byte JS inline), `original-pretty.js`.
Probe live: `GET /api/me`, `/api/jobs`, `/api/history` tanpa sesi → `401 {"error":"Sesi berakhir. Silakan masuk kembali."}`.

## 1. Ringkasan

**Cron Nazuaf — Penjadwal URL.** Layanan cron job sederhana: pengguna daftar/masuk, membuat job yang memanggil sebuah URL publik (GET) secara otomatis sesuai jadwal, lalu melihat riwayat eksekusinya.

- Satu file SPA, tanpa framework: HTML + CSS inline (6.666 byte) + JS vanilla inline (26.763 byte). Semua render di client (`#app`), semua data lewat `fetch('/api'+path, {credentials:'same-origin'})`.
- Backend (tidak terlihat source-nya, disimpulkan dari footer + perilaku API): **Cloudflare Workers + D1** — footer dashboard: `Cron Nazuaf · Powered by Cloudflare Workers & D1`.
- Bahasa UI: Indonesia. Brand: `#b83f1d` / `#d75a2d`, font Inter/system. Judul: `Cron Nazuaf — Penjadwal URL`, deskripsi: `Layanan cron job sederhana untuk menjalankan URL secara otomatis sesuai jadwal.`
- Tidak ada verifikasi email. Password disimpan sebagai hash, bukan teks biasa.

## 2. Fitur / halaman

### Auth (`showAuth`: login / register / forgot / reset)
- Login: email + password (10–100 karakter).
- Register: nama (max 50) + email + password.
- Lupa password: `POST /auth/forgot {email}` → balasan `d.message` ditampilkan; reset lewat `?reset=<token>` di URL → `POST /auth/reset {token, newPassword, confirmPassword}`.
- Logout: `POST /auth/logout`, hapus sesi.
- Sesi: cookie same-origin (HttpOnly, diasumsikan), `/api/me` mengembalikan user + jobs.

### Dashboard (3 tab: Cron jobs / Riwayat eksekusi / Akun)
- Statistik: Total job, Aktif, Nonaktif.
- Daftar job: judul, URL, teks jadwal, `Berikutnya: next_run_at`, `Terakhir: last_run_at`, pill Aktif/Nonaktif + status terakhir (`last_status` + `last_http_code`).
- Aksi per job: Jalankan (run now), Jeda/Aktifkan (toggle), Edit, Hapus (konfirmasi, hapus beserta riwayatnya).

### Job — form buat/edit (`openJob`)
- Nama job: max 80, contoh `Ping website utama`.
- URL: `type=url`, wajib `http://` atau `https://`, metode **GET** saja.
- Jadwal — 6 tipe, disimpan sebagai JSON `schedule_json`:
  - `interval`: `minutes` dari opsi `[1,2,5,10,15,30,60,120,180,240,360,480,720]`, default 15.
  - `daily`: `time` (HH:MM, default `09:00`) + `timezone`.
  - `weekly`: `weekday` 0=Minggu..6=Sabtu (default 1=Senin) + `time` + `timezone`.
  - `monthly`: `day` 1–28 + `time` + `timezone`.
  - `yearly`: `month` 1–12 + `day` 1–28 + `time` + `timezone`.
  - `custom`: `cron` 5 kolom UTC, default `*/15 * * * *`, format `menit jam tanggal bulan hari`.
- Zona waktu (9): `Asia/Singapore` (default), `Asia/Kuala_Lumpur`, `Asia/Jakarta`, `Asia/Makassar`, `Asia/Jayapura`, `UTC`, `Asia/Tokyo`, `Europe/London`, `America/New_York`.
- Checkbox: `save_history` (default on) — simpan respons/riwayat eksekusi; `enabled` (default on).
- Teks jadwal (`scheduleText`): interval → `Setiap X menit/jam`; daily → `Setiap hari, HH:MM (tz)`; weekly → `Setiap <hari>, HH:MM (tz)`; monthly → `Tanggal D tiap bulan, HH:MM (tz)`; yearly → `Setiap D/M, HH:MM (tz)`; custom → `Cron: <expr> (UTC)`.

### Riwayat eksekusi
- `GET /history` — hingga 100 eksekusi terakhir yang disimpan.
- Kolom: Job (title), Waktu (`executed_at`), Status (Berhasil/Gagal), HTTP (`http_code`), Durasi (`duration_ms` ms), Pesan (`message`), tombol DETAILS.
- Details modal: waktu, status + HTTP, durasi, **response headers** (JSON `response_headers`, diurutkan alfabetis; kalau kosong: `Header respons belum tersedia untuk eksekusi ini. Eksekusi lama dibuat sebelum fitur Details ditambahkan.`).

### Akun
- Info: nama, email, `Akun dibuat <created_at>`, pill Aktif. Catatan: `Akun tidak memerlukan verifikasi email. Jangan gunakan password yang sama dengan akun penting lainnya.`
- Proteksi kata sandi (ditampilkan di UI): **salt acak + PBKDF2-HMAC-SHA-256, 100.000 iterasi**.
- Ganti Email: `POST /account/email {currentPassword, newEmail}`.
- Ganti Sandi: `POST /account/password {currentPassword, newPassword, confirmPassword}` — sukses: `Password berhasil diperbarui. Sesi perangkat lain telah diakhiri.` (revoke sesi lain).
- Hapus Akun: `POST /account/delete {currentPassword, confirmation}` — confirmation harus persis `HAPUS AKUN`, konfirmasi `confirm()` dulu; hapus akun + seluruh job + riwayat, permanen.

## 3. Kontrak API (semua di bawah `/api`, JSON, error `{error: string}`)

| Method | Path | Keterangan |
|---|---|---|
| POST | `/auth/register` | `{name, email, password}` |
| POST | `/auth/login` | `{email, password}` |
| POST | `/auth/logout` | `{}` |
| POST | `/auth/forgot` | `{email}` → `{message}` |
| POST | `/auth/reset` | `{token, newPassword, confirmPassword}` |
| GET | `/me` | `{user: {name, email, created_at, ...}, jobs: [...]}` |
| GET | `/jobs` | `{jobs: [...]}` |
| POST | `/jobs` | `{title, url, schedule, save_history, enabled}` |
| PATCH | `/jobs/:id` | update sebagian (dipakai toggle `enabled` + edit) |
| DELETE | `/jobs/:id` | hapus job + riwayatnya |
| POST | `/jobs/:id/run` | jalankan sekarang → `{status, http_code?}` |
| GET | `/history` | `{logs: [...]}` — max 100 |
| POST | `/account/email` | `{currentPassword, newEmail}` → `{email}` |
| POST | `/account/password` | `{currentPassword, newPassword, confirmPassword}` |
| POST | `/account/delete` | `{currentPassword, confirmation}` |

Field job (dari JS): `id, title, url, schedule_json, enabled, save_history, next_run_at, last_run_at, last_status (success/failed/never), last_http_code`.
Field log: `id, title, executed_at, status (success/failed), http_code, duration_ms, message, response_headers (JSON string)`.

## 4. Perilaku backend yang harus direplikasi (tidak terlihat di frontend)

- Scheduler: job `enabled` yang `next_run_at <= now` dieksekusi (GET URL, timeout wajar ~30 dtk), lalu `next_run_at` dihitung ulang dari jadwalnya; `last_run_at/last_status/last_http_code` diperbarui; log ditulis hanya jika `save_history`.
- `success` = HTTP 2xx (asumsi wajar; verifikasi saat uji: 200 → success, 4xx/5xx/timeout/DNS gagal → failed + `message` berisi penyebab).
- `next_run_at`: interval = `last/next + minutes`; daily/weekly/monthly/yearly = `time` berikutnya di `timezone` yang dipilih (harus handle DST untuk Europe/London & America/New_York, dan day 1–28 agar aman); custom = ekspresi cron 5 kolom berikutnya dalam UTC.
- Reset password: token sekali pakai + kedaluwarsa (asumsi 1 jam); tanpa SMTP terkonfigurasi, token dicetak ke log server agar bisa diuji.
- Validasi server (cerminkan batas frontend): nama ≤50, judul ≤80, password 10–100, URL hanya http/https, `day` 1–28, `minutes` dari daftar opsi, cron 5 kolom valid, email valid & unik.

## 5. Keputusan porting ke Rust

- **Target: bukan Cloudflare Workers.** Rust di Workers butuh workers-rs/WASM + D1 binding — rapuh dan tidak sepadan untuk port ini. Target port: **server Rust mandiri (bisa jalan di VPS/VM/Docker)** yang perilakunya identik dari sisi pengguna.
- Stack: Rust + **Axum** + **Tokio** (scheduler in-process, tick tiap 60 detik — cukup karena jadwal minimum 1 menit) + **SQLite** (rusqlite/sqlx; skema setara D1, file lokal) + **reqwest** (eksekusi GET) + **chrono + chrono-tz** (jadwal ber-timezone) + **cron** crate (custom expression) + **pbkdf2/sha2** (hash persis 100k iterasi, agar kredensial lama tetap bisa diverifikasi bila DB dipindah) + **serde**.
- Frontend: **jangan tulis ulang.** Sajikan `original.html` apa adanya sebagai static file di `/` (satu-satunya halaman). Semua perilaku UI, teks Indonesia, warna, dan kontrak `/api/*` harus tetap sama persis.
- Yang TIDAK di-porting: tidak ada deploy ke cron.nazuaf.com, tidak ada perubahan pada situs live, tidak ada SMTP (cetak reset link ke log), tidak ada fitur baru.
- Bukti selesai: `cargo build` + `cargo test` lolos; server jalan; alur `register → login → buat job → run now → history → toggle → delete` terverifikasi via curl; perhitungan `next_run_at` (interval, daily Asia/Kuala_Lumpur, custom cron) terverifikasi oleh unit test.
