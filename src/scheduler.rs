use crate::db::{Db, JobRow};
use chrono::{Datelike, Duration, LocalResult, NaiveDate, NaiveDateTime, NaiveTime, TimeZone, Utc};
use chrono_tz::Tz;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::str::FromStr;
use std::time::{Duration as StdDuration, Instant};

pub const ALLOWED_INTERVAL_MINUTES: &[u32] = &[
    1, 2, 5, 10, 15, 30, 60, 120, 180, 240, 360, 480, 720,
];

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum Schedule {
    Interval {
        minutes: u32,
    },
    Daily {
        time: String,
        timezone: String,
    },
    Weekly {
        weekday: u32,
        time: String,
        timezone: String,
    },
    Monthly {
        day: u32,
        time: String,
        timezone: String,
    },
    Yearly {
        month: u32,
        day: u32,
        time: String,
        timezone: String,
    },
    Custom {
        cron: String,
    },
}

pub fn validate_url(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("URL tidak boleh kosong.".to_string());
    }
    let parsed = url::Url::parse(trimmed).map_err(|_| "Format URL tidak valid.".to_string())?;
    match parsed.scheme() {
        "http" | "https" => {}
        _ => return Err("URL harus menggunakan protokol http:// atau https://.".to_string()),
    }
    if parsed.host_str().is_none() {
        return Err("URL harus memiliki host yang valid.".to_string());
    }
    Ok(trimmed.to_string())
}

fn parse_hhmm(time_str: &str) -> Result<NaiveTime, String> {
    let parts: Vec<&str> = time_str.trim().split(':').collect();
    if parts.len() != 2 {
        return Err("Format jam harus HH:MM.".to_string());
    }
    let hour: u32 = parts[0]
        .parse()
        .map_err(|_| "Format jam tidak valid.".to_string())?;
    let minute: u32 = parts[1]
        .parse()
        .map_err(|_| "Format menit tidak valid.".to_string())?;
    NaiveTime::from_hms_opt(hour, minute, 0)
        .ok_or_else(|| "Jam harus antara 00:00 sampai 23:59.".to_string())
}

fn parse_timezone(tz_str: &str) -> Result<Tz, String> {
    tz_str
        .trim()
        .parse::<Tz>()
        .map_err(|_| format!("Zona waktu tidak dikenal: {}", tz_str))
}

fn parse_cron_5(expr: &str) -> Result<cron::Schedule, String> {
    let trimmed = expr.trim();
    let fields: Vec<&str> = trimmed.split_whitespace().collect();
    if fields.len() != 5 {
        return Err("Ekspresi cron harus terdiri dari 5 kolom (menit jam tanggal bulan hari).".to_string());
    }
    let six_field = format!("0 {}", trimmed);
    cron::Schedule::from_str(&six_field)
        .map_err(|e| format!("Ekspresi cron tidak valid: {}", e))
}

pub fn validate_schedule(schedule: &Schedule) -> Result<(), String> {
    match schedule {
        Schedule::Interval { minutes } => {
            if !ALLOWED_INTERVAL_MINUTES.contains(minutes) {
                return Err("Interval menit tidak valid.".to_string());
            }
            Ok(())
        }
        Schedule::Daily { time, timezone } => {
            parse_hhmm(time)?;
            parse_timezone(timezone)?;
            Ok(())
        }
        Schedule::Weekly {
            weekday,
            time,
            timezone,
        } => {
            if *weekday > 6 {
                return Err("Hari harus antara 0 (Minggu) sampai 6 (Sabtu).".to_string());
            }
            parse_hhmm(time)?;
            parse_timezone(timezone)?;
            Ok(())
        }
        Schedule::Monthly {
            day,
            time,
            timezone,
        } => {
            if *day < 1 || *day > 28 {
                return Err("Tanggal harus antara 1 sampai 28.".to_string());
            }
            parse_hhmm(time)?;
            parse_timezone(timezone)?;
            Ok(())
        }
        Schedule::Yearly {
            month,
            day,
            time,
            timezone,
        } => {
            if *month < 1 || *month > 12 {
                return Err("Bulan harus antara 1 sampai 12.".to_string());
            }
            if *day < 1 || *day > 28 {
                return Err("Tanggal harus antara 1 sampai 28.".to_string());
            }
            parse_hhmm(time)?;
            parse_timezone(timezone)?;
            Ok(())
        }
        Schedule::Custom { cron } => {
            parse_cron_5(cron)?;
            Ok(())
        }
    }
}

/// Resolve a local NaiveDateTime in `tz`, handling DST transitions safely:
/// - Ambiguous (fall-back): pick earliest occurrence.
/// - Non-existent (spring-forward gap): advance minute-by-minute to the first valid local instant.
fn resolve_local_in_tz(tz: Tz, naive: NaiveDateTime) -> chrono::DateTime<Utc> {
    match tz.from_local_datetime(&naive) {
        LocalResult::Single(dt) => dt.with_timezone(&Utc),
        LocalResult::Ambiguous(earliest, _latest) => earliest.with_timezone(&Utc),
        LocalResult::None => {
            let mut cursor = naive;
            for _ in 0..180 {
                cursor += Duration::minutes(1);
                match tz.from_local_datetime(&cursor) {
                    LocalResult::Single(dt) => return dt.with_timezone(&Utc),
                    LocalResult::Ambiguous(earliest, _) => return earliest.with_timezone(&Utc),
                    LocalResult::None => continue,
                }
            }
            Utc.from_utc_datetime(&naive)
        }
    }
}

/// Pure function to compute the next run timestamp (in Unix milliseconds).
/// - `now_ms`: current time in Unix milliseconds.
/// - `prev_next_run_ms`: optional previous `next_run_at` (used as reference for `interval`).
pub fn compute_next_run_at(
    schedule: &Schedule,
    now_ms: i64,
    prev_next_run_ms: Option<i64>,
) -> Result<i64, String> {
    validate_schedule(schedule)?;
    let now_utc = chrono::DateTime::from_timestamp_millis(now_ms)
        .ok_or_else(|| "Timestamp saat ini tidak valid.".to_string())?;

    match schedule {
        Schedule::Interval { minutes } => {
            let step_ms = (*minutes as i64) * 60_000;
            let base = prev_next_run_ms.unwrap_or(now_ms);
            let mut next = base + step_ms;
            if next <= now_ms {
                let missed = (now_ms - next) / step_ms + 1;
                next += missed * step_ms;
            }
            Ok(next)
        }
        Schedule::Daily { time, timezone } => {
            let naive_time = parse_hhmm(time)?;
            let tz = parse_timezone(timezone)?;
            let local_now = now_utc.with_timezone(&tz);
            let base_date = local_now.date_naive();

            for offset in 0..=2 {
                let d = base_date + Duration::days(offset);
                let dt = resolve_local_in_tz(tz, d.and_time(naive_time));
                if dt.timestamp_millis() > now_ms {
                    return Ok(dt.timestamp_millis());
                }
            }
            Err("Gagal menghitung jadwal harian berikutnya.".to_string())
        }
        Schedule::Weekly {
            weekday,
            time,
            timezone,
        } => {
            let naive_time = parse_hhmm(time)?;
            let tz = parse_timezone(timezone)?;
            let local_now = now_utc.with_timezone(&tz);
            let base_date = local_now.date_naive();

            for offset in 0..=14 {
                let d = base_date + Duration::days(offset);
                if d.weekday().num_days_from_sunday() == *weekday {
                    let dt = resolve_local_in_tz(tz, d.and_time(naive_time));
                    if dt.timestamp_millis() > now_ms {
                        return Ok(dt.timestamp_millis());
                    }
                }
            }
            Err("Gagal menghitung jadwal mingguan berikutnya.".to_string())
        }
        Schedule::Monthly {
            day,
            time,
            timezone,
        } => {
            let naive_time = parse_hhmm(time)?;
            let tz = parse_timezone(timezone)?;
            let local_now = now_utc.with_timezone(&tz);
            let mut year = local_now.year();
            let mut month = local_now.month();

            for _ in 0..3 {
                if let Some(d) = NaiveDate::from_ymd_opt(year, month, *day) {
                    let dt = resolve_local_in_tz(tz, d.and_time(naive_time));
                    if dt.timestamp_millis() > now_ms {
                        return Ok(dt.timestamp_millis());
                    }
                }
                if month == 12 {
                    month = 1;
                    year += 1;
                } else {
                    month += 1;
                }
            }
            Err("Gagal menghitung jadwal bulanan berikutnya.".to_string())
        }
        Schedule::Yearly {
            month,
            day,
            time,
            timezone,
        } => {
            let naive_time = parse_hhmm(time)?;
            let tz = parse_timezone(timezone)?;
            let local_now = now_utc.with_timezone(&tz);
            let start_year = local_now.year();

            for year in start_year..=(start_year + 2) {
                if let Some(d) = NaiveDate::from_ymd_opt(year, *month, *day) {
                    let dt = resolve_local_in_tz(tz, d.and_time(naive_time));
                    if dt.timestamp_millis() > now_ms {
                        return Ok(dt.timestamp_millis());
                    }
                }
            }
            Err("Gagal menghitung jadwal tahunan berikutnya.".to_string())
        }
        Schedule::Custom { cron } => {
            let sched = parse_cron_5(cron)?;
            let next = sched
                .after(&now_utc)
                .next()
                .ok_or_else(|| "Ekspresi cron tidak memiliki waktu eksekusi berikutnya.".to_string())?;
            Ok(next.timestamp_millis())
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct RunResult {
    pub status: String,
    pub http_code: Option<i64>,
}

pub fn build_http_client() -> reqwest::Client {
    reqwest::Client::builder()
        .timeout(StdDuration::from_secs(30))
        .redirect(reqwest::redirect::Policy::limited(5))
        .user_agent("Cron-Nazuaf/1.0")
        .build()
        .expect("failed to build reqwest client")
}

pub async fn execute_job(
    db: &Db,
    client: &reqwest::Client,
    job: &JobRow,
    from_scheduler: bool,
) -> Result<RunResult, String> {
    let started = Instant::now();
    let executed_at = Utc::now().timestamp_millis();

    let (status, http_code, message, response_headers) = match client.get(&job.url).send().await {
        Ok(resp) => {
            let status_code = resp.status();
            let code = status_code.as_u16() as i64;
            let status_str = if status_code.is_success() {
                "success".to_string()
            } else {
                "failed".to_string()
            };
            let msg = format!("HTTP {}", code);

            let mut headers_map: BTreeMap<String, String> = BTreeMap::new();
            for (name, value) in resp.headers().iter() {
                let k = name.as_str().to_lowercase();
                let v = value.to_str().unwrap_or("").to_string();
                headers_map
                    .entry(k)
                    .and_modify(|existing| {
                        existing.push_str(", ");
                        existing.push_str(&v);
                    })
                    .or_insert(v);
            }
            let headers_json =
                serde_json::to_string(&headers_map).unwrap_or_else(|_| "{}".to_string());
            (status_str, Some(code), msg, headers_json)
        }
        Err(err) => {
            let msg = if err.is_timeout() {
                "Timeout setelah 30 detik".to_string()
            } else {
                format!("Gagal terhubung: {}", err)
            };
            ("failed".to_string(), None, msg, "{}".to_string())
        }
    };

    let duration_ms = started.elapsed().as_millis() as i64;
    let now_after = Utc::now().timestamp_millis();

    let next_run_at = if job.enabled {
        match serde_json::from_str::<Schedule>(&job.schedule_json) {
            Ok(sched) => {
                let prev = if from_scheduler {
                    job.next_run_at
                } else {
                    None
                };
                compute_next_run_at(&sched, now_after, prev).ok()
            }
            Err(_) => None,
        }
    } else {
        None
    };

    db.record_job_execution(
        job,
        executed_at,
        &status,
        http_code,
        duration_ms,
        &message,
        &response_headers,
        next_run_at,
    )
    .map_err(|e| format!("Gagal menyimpan hasil eksekusi: {}", e))?;

    Ok(RunResult { status, http_code })
}

pub fn spawn_scheduler(db: Db, client: reqwest::Client) {
    tokio::spawn(async move {
        let mut ticker = tokio::time::interval(StdDuration::from_secs(60));
        ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        loop {
            ticker.tick().await;
            let now_ms = Utc::now().timestamp_millis();
            match db.list_due_jobs(now_ms) {
                Ok(due_jobs) => {
                    for job in due_jobs {
                        if let Err(err) = execute_job(&db, &client, &job, true).await {
                            eprintln!("[scheduler] gagal menjalankan job {}: {}", job.id, err);
                        }
                    }
                }
                Err(err) => {
                    eprintln!("[scheduler] gagal mengambil daftar job: {}", err);
                }
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    #[test]
    fn test_next_run_interval() {
        let now = Utc.with_ymd_and_hms(2026, 12, 9, 10, 0, 0).unwrap().timestamp_millis();
        let sched = Schedule::Interval { minutes: 15 };
        let next = compute_next_run_at(&sched, now, None).unwrap();
        assert_eq!(next, now + 15 * 60_000);

        // From previous next_run_at
        let prev = now - 5_000;
        let next_from_prev = compute_next_run_at(&sched, now, Some(prev)).unwrap();
        assert_eq!(next_from_prev, prev + 15 * 60_000);
    }

    #[test]
    fn test_next_run_daily_kuala_lumpur() {
        // 2026-12-09 00:30:00 UTC = 2026-12-09 08:30:00 Asia/Kuala_Lumpur (UTC+8)
        let now = Utc.with_ymd_and_hms(2026, 12, 9, 0, 30, 0).unwrap().timestamp_millis();
        let sched = Schedule::Daily {
            time: "09:00".to_string(),
            timezone: "Asia/Kuala_Lumpur".to_string(),
        };
        let next = compute_next_run_at(&sched, now, None).unwrap();
        // Should be 2026-12-09 09:00:00+08:00 = 2026-12-09 01:00:00 UTC
        let expected = Utc.with_ymd_and_hms(2026, 12, 9, 1, 0, 0).unwrap().timestamp_millis();
        assert_eq!(next, expected);

        // After 09:00 MYT (e.g. 01:05 UTC = 09:05 MYT), next run should be next day 01:00 UTC
        let now_after = Utc.with_ymd_and_hms(2026, 12, 9, 1, 5, 0).unwrap().timestamp_millis();
        let next_day = compute_next_run_at(&sched, now_after, None).unwrap();
        let expected_next_day = Utc.with_ymd_and_hms(2026, 12, 10, 1, 0, 0).unwrap().timestamp_millis();
        assert_eq!(next_day, expected_next_day);
    }

    #[test]
    fn test_next_run_custom_cron() {
        let now = Utc.with_ymd_and_hms(2026, 12, 9, 10, 7, 30).unwrap().timestamp_millis();
        let sched = Schedule::Custom {
            cron: "*/15 * * * *".to_string(),
        };
        let next = compute_next_run_at(&sched, now, None).unwrap();
        let expected = Utc.with_ymd_and_hms(2026, 12, 9, 10, 15, 0).unwrap().timestamp_millis();
        assert_eq!(next, expected);
    }

    #[test]
    fn test_validate_url() {
        assert!(validate_url("https://example.com/").is_ok());
        assert!(validate_url("http://localhost:3001/ping").is_ok());
        assert!(validate_url("ftp://example.com/file").is_err());
        assert!(validate_url("javascript:alert(1)").is_err());
        assert!(validate_url("not-a-url").is_err());
    }

    #[test]
    fn test_unknown_timezone_rejected() {
        let sched = Schedule::Daily {
            time: "09:00".to_string(),
            timezone: "Mars/Olympus".to_string(),
        };
        assert!(validate_schedule(&sched).is_err());
    }
}
