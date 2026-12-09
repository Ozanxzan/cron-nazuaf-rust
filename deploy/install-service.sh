#!/usr/bin/env bash
# Pasang ulang cron-nazuaf-rust.service sebagai SYSTEM service.
# Dipakai karena /etc/systemd/system/ TIDAK persisten (hilang saat VM diganti),
# sementara file ini + cron-nazuaf-rust.service tersimpan di ~/workspace/cron-nazuaf-rust/deploy/ (persisten).
# Systemd user (--user) TIDAK jalan di VM ini (tidak ada bus user), jadi pakai system service.
# Pemakaian: bash ~/workspace/cron-nazuaf-rust/deploy/install-service.sh
set -euo pipefail
SRC="/home/hatch/workspace/cron-nazuaf-rust/deploy/cron-nazuaf-rust.service"
DST="/etc/systemd/system/cron-nazuaf-rust.service"
if [ ! -f "$SRC" ]; then echo "tidak ada $SRC" >&2; exit 1; fi
cp "$SRC" "$DST"
systemctl daemon-reload
systemctl enable cron-nazuaf-rust.service
systemctl restart cron-nazuaf-rust.service
systemctl status cron-nazuaf-rust.service --no-pager | head -n 15
