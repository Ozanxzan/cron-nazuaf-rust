# BRIEF — Porting cron.nazuaf.com ke Rust (via agy)

Kerjakan HANYA yang tertulis di brief ini. Jangan menambah fitur, refactor, atau perbaikan lain; kalau menemukan hal lain, catat saja di laporan akhir. Jangan deploy apa pun, jangan sentuh situs live cron.nazuaf.com, jangan pakai kredensial apa pun, jangan buat gambar/video.

Direktori kerja: `/home/hatch/workspace/cron-nazuaf-rust/` — semua file hasil kerja ada di sini.
Referensi (JANGAN diubah): `ANALYSIS.md` (baca dulu sampai habis), `original.html`, `original.js`, `original-pretty.js`.
Toolchain Rust SUDAH terpasang tapi TIDAK ada di PATH shell non-login: pakai path lengkap `~/.cargo/bin/cargo` dan `~/.cargo/bin/rustc` (toolchain stable-x86_64-unknown-linux-gnu). Kalau `cargo` tidak ditemukan, export `PATH="$HOME/.cargo/bin:$PATH"` di tiap perintah shell.

Log ke Muse Live di awal dan akhir (perintah shell biasa):
- awal: `/home/hatch/workspace/muse-live/live-log muse "Mulai agy: porting cron.nazuaf.com ke Rust"`
- akhir: `/home/hatch/workspace/muse-live/live-log muse "Selesai agy: porting cron.nazuaf.com ke Rust — <ringkasan 1 baris: build/test lolos/gagal>"`

## Tugas

Bangun ulang backend + scheduler cron.nazuaf.com dalam Rust, dengan frontend yang SAMA PERSIS.

### 1. Stack (terkunci)
Rust edition 2021, Axum, Tokio, SQLite (rusqlite ATAU sqlx — pilih satu, yang paling sedikit masalah), reqwest (blocking/async dengan timeout 30 detik), chrono + chrono-tz, crate `cron` untuk ekspresi custom, pbkdf2 + sha2 + rand (hash password), serde/serde_json, tower-http. Jangan pakai framework JS/TS apa pun.

### 2. Frontend — jangan tulis ulang
Sajikan `original.html` apa adanya sebagai file statis di `/` (salin ke `static/index.html` atau embed dengan `include_str!` — pilih satu, konsisten). Semua teks Indonesia, warna, CSS, dan JS inline harus tetap sama. Jangan redesign, jangan ubah satu kata pun di UI.

### 3. Database SQLite — skema setara D1 asli
Buat migrasi/skema di `migrations/` atau di kode saat startup (file DB default `cron-nazuaf.db`, bisa diubah lewat env `DATABASE_URL`):
- `users(id TEXT PK, name TEXT, email TEXT UNIQUE, password_hash TEXT, password_salt TEXT, created_at INTEGER)`
  - Hash: PBKDF2-HMAC-SHA-256, 100.000 iterasi, salt acak 16 byte — PERSIS seperti aslinya, supaya hash lama tetap bisa diverifikasi. Simpan salt + hash terpisah atau dalam format standar yang terdokumentasi di README.
- `sessions(id TEXT PK, user_id TEXT, created_at INTEGER, expires_at INTEGER)` — token sesi acak 32 byte; cookie `session` HttpOnly, SameSite=Lax, Path=/.
- `jobs(id TEXT PK, user_id TEXT, title TEXT, url TEXT, schedule_json TEXT, save_history INTEGER, enabled INTEGER, next_run_at INTEGER NULL, last_run_at INTEGER NULL, last_status TEXT NULL, last_http_code INTEGER NULL, created_at INTEGER, updated_at INTEGER)`
- `executions(id TEXT PK, job_id TEXT, user_id TEXT, title TEXT, executed_at INTEGER, status TEXT, http_code INTEGER NULL, duration_ms INTEGER, message TEXT, response_headers TEXT)` — hanya ditulis bila `save_history=1`.
- `password_resets(id TEXT PK, user_id TEXT, token_hash TEXT, expires_at INTEGER, used INTEGER)`
- Hapus job → hapus executions-nya (cascade). Hapus akun → hapus semua job, executions, sessions, resets milik user itu.

### 4. Kontrak API — HARUS identik dengan aslinya
Semua di bawah `/api`, JSON, `Content-Type: application/json`. Error SELALU `{"error": "<pesan Indonesia>"}` dengan status HTTP yang tepat. Tanpa sesi (kecuali endpoint auth publik) → `401 {"error":"Sesi berakhir. Silakan masuk kembali."}`.
- `POST /auth/register` `{name<=50, email, password 10-100}` → buat user + sesi. Email sudah terdaftar → 400.
- `POST /auth/login` `{email, password}` → sesi (cookie). Salah → 401 dengan pesan Indonesia yang tidak membocorkan mana yang salah.
- `POST /auth/logout` `{}` → hapus sesi.
- `POST /auth/forgot` `{email}` → SELALU balas sukses generik `{message: "Jika email terdaftar, tautan reset telah dikirim."}` (jangan bocorkan apakah email ada). Kalau user ada, buat token reset (acak, hash di DB, kedaluwarsa 1 jam) dan CETAK link `http://localhost:<PORT>/?reset=<token>` ke log server (stdout) — TIDAK ada SMTP.
- `POST /auth/reset` `{token, newPassword 10-100, confirmPassword}` → token valid + belum dipakai + belum kedaluwarsa, password cocok, lalu ubah password + tandai token terpakai + hapus semua sesi user itu.
- `GET /me` → `{user: {id, name, email, created_at}, jobs: [...]}`.
- `GET /jobs` → `{jobs: [...]}` milik user yang login.
- `POST /jobs` `{title<=80, url, schedule, save_history, enabled}` → buat job, hitung `next_run_at` awal. Validasi: URL wajib http/https (tolak yang lain + tolak host localhost/privat? TIDAK — jangan tolak localhost, itu dibutuhkan untuk pengujian; cukup tolak skema non-http/https), `schedule` harus salah satu dari 6 tipe di ANALYSIS.md dengan field yang valid.
- `PATCH /jobs/:id` → update sebagian (title/url/schedule/save_history/enabled); bila schedule berubah, hitung ulang `next_run_at`.
- `DELETE /jobs/:id` → hapus job + executions-nya.
- `POST /jobs/:id/run` → jalankan SEKARANG (GET URL, catat hasil seperti scheduler), balas `{status: "success"|"failed", http_code: <n>|null}`.
- `GET /history` → `{logs: [...]}` max 100 terbaru milik user, urut terbaru dulu.
- `POST /account/email` `{currentPassword, newEmail}` → verifikasi password lama, email baru belum dipakai user lain, update.
- `POST /account/password` `{currentPassword, newPassword, confirmPassword}` → verifikasi lama, ubah, HAPUS semua sesi lain user itu (sesi saat ini tetap jalan).
- `POST /account/delete` `{currentPassword, confirmation}` → confirmation harus persis `HAPUS AKUN`, verifikasi password, hapus semua data user + sesi.
- Job yang dikembalikan: `id, title, url, schedule_json (string JSON), enabled, save_history, next_run_at, last_run_at, last_status, last_http_code` — nama field persis ini, karena frontend memakainya.
- Log yang dikembalikan: `id, title, executed_at, status, http_code, duration_ms, message, response_headers (string JSON)`.

### 5. Scheduler + perhitungan next_run_at
- Background task Tokio: tick tiap 60 detik, ambil job `enabled=1 AND next_run_at IS NOT NULL AND next_run_at <= now`, jalankan satu per satu.
- Eksekusi satu job: GET URL (reqwest, timeout 30 dtk, ikuti redirect maks 5, User-Agent `Cron-Nazuaf/1.0`), ukur `duration_ms`, ambil `http_code` + semua response header (simpan sebagai JSON string `{nama: nilai}`), `status="success"` bila HTTP 2xx else `"failed"`, `message` = ringkasan Indonesia (mis. `HTTP 200`, `Timeout setelah 30 detik`, `Gagal terhubung: <alasan>` — JANGAN simpan body respons).
- Setelah eksekusi: update `last_run_at/last_status/last_http_code`, hitung `next_run_at` berikutnya, tulis execution hanya bila `save_history=1`.
- `next_run_at` (tulis sebagai fungsi murni + unit test):
  - `interval`: dari waktu acuan (next_run_at lama, atau now bila baru) + `minutes`.
  - `daily`: `time` berikutnya di `timezone` (chrono-tz, handle DST).
  - `weekly`: `weekday` + `time` berikutnya di `timezone`.
  - `monthly`: tanggal `day` (1–28) bulan ini/berikutnya + `time` di `timezone`.
  - `yearly`: `month` + `day` tahun ini/berikutnya + `time` di `timezone`.
  - `custom`: ekspresi cron 5 kolom berikutnya dalam UTC (crate `cron`).
  - Zona waktu yang didukung minimal 9 zona di ANALYSIS.md; zona tidak dikenal → 400.

### 6. Konfigurasi & berkas
- `Cargo.toml`, `src/main.rs` (boleh pecah ke modul `src/auth.rs`, `src/scheduler.rs`, `src/db.rs`, `src/handlers.rs` bila lebih rapi).
- Env: `PORT` (default 3000), `DATABASE_URL` atau `DB_PATH` (default `cron-nazuaf.db`), `HOST` (default `127.0.0.1`).
- `README.md`: cara build (`~/.cargo/bin/cargo build --release`), cara jalan (`PORT=3000 ~/.cargo/bin/cargo run --release`), env vars, skema DB, daftar endpoint, cara uji reset-password (baca link dari log server), dan catatan bahwa ini port Rust dari Worker+D1 asli (target deploy: server mandiri, BUKAN Cloudflare Workers).
- `.gitignore`: `target/`, `*.db`, `*.db-journal`.

### 7. Verifikasi WAJIB sebelum mengaku selesai (jalankan semuanya, jangan klaim tanpa bukti)
1. `~/.cargo/bin/cargo build` (boleh `--release` bila waktu memungkinkan) — harus lolos tanpa error.
2. `~/.cargo/bin/cargo test` — harus lolos. Minimal unit test: next_run interval, next_run daily `Asia/Kuala_Lumpur`, next_run custom cron `*/15 * * * *`, hash password + verify (benar lolos, salah ditolak), validasi URL (http/https lolos, ftp ditolak).
3. Jalankan server di PORT bebas (mis. 3001) di background, lalu uji end-to-end dengan curl:
   - `GET /api/me` tanpa cookie → 401.
   - register → login (simpan cookie) → `GET /api/me` → 200.
   - buat job interval 15 menit ke `https://example.com/` → 200 + `next_run_at` terisi.
   - `POST /jobs/:id/run` → balas status + http_code.
   - `GET /history` → ada 1 log (bila save_history on).
   - toggle job (PATCH enabled=false) → job nonaktif.
   - buat job custom cron + job daily Asia/Kuala_Lumpur → next_run_at masuk akal.
   - `GET /` → HTML asli tersaji (cek judul `Cron Nazuaf` ada).
   - hapus job → hilang dari daftar.
   Catat SEMUA hasil curl itu di laporan akhir (status + bukti singkat per langkah). Bila ada langkah gagal, perbaiki sampai lolos — jangan laporkan "hampir selesai".

## Larangan
- Jangan ubah `original.html`, `original.js`, `original-pretty.js`, `ANALYSIS.md`.
- Jangan commit/push ke git mana pun (tidak ada repo di sini). Jangan deploy ke internet.
- Jangan buat gambar/video.
- Jangan tambah fitur (tidak ada rate limit baru, tidak ada admin panel, tidak ada email SMTP, tidak ada 2FA).

Laporan akhir: file apa yang dibuat/diubah, hasil `cargo build`, hasil `cargo test` (jumlah test lolos), hasil tiap langkah curl di atas, cara menjalankan server, dan apa pun yang TIDAK selesai (jujur, jangan disembunyikan).
