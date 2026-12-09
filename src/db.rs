use rusqlite::{params, Connection, OptionalExtension};
use serde::Serialize;
use std::sync::{Arc, Mutex};

#[derive(Clone)]
pub struct Db {
    conn: Arc<Mutex<Connection>>,
}

#[derive(Debug, Clone, Serialize)]
pub struct UserRow {
    pub id: String,
    pub name: String,
    pub email: String,
    #[serde(skip_serializing)]
    pub password_hash: String,
    #[serde(skip_serializing)]
    pub password_salt: String,
    pub created_at: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct JobRow {
    pub id: String,
    #[serde(skip_serializing)]
    pub user_id: String,
    pub title: String,
    pub url: String,
    pub schedule_json: String,
    pub enabled: bool,
    pub save_history: bool,
    pub next_run_at: Option<i64>,
    pub last_run_at: Option<i64>,
    pub last_status: Option<String>,
    pub last_http_code: Option<i64>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ExecutionRow {
    pub id: String,
    pub title: String,
    pub executed_at: i64,
    pub status: String,
    pub http_code: Option<i64>,
    pub duration_ms: i64,
    pub message: String,
    pub response_headers: String,
}

#[derive(Debug, Clone)]
pub struct PasswordResetRow {
    pub id: String,
    pub user_id: String,
    pub expires_at: i64,
    pub used: bool,
}

impl Db {
    pub fn open(path: &str) -> Result<Self, rusqlite::Error> {
        let conn = Connection::open(path)?;
        conn.execute_batch(
            "
            PRAGMA foreign_keys = ON;
            PRAGMA journal_mode = WAL;
            PRAGMA busy_timeout = 5000;

            CREATE TABLE IF NOT EXISTS users (
                id TEXT PRIMARY KEY,
                name TEXT NOT NULL,
                email TEXT NOT NULL UNIQUE,
                password_hash TEXT NOT NULL,
                password_salt TEXT NOT NULL,
                created_at INTEGER NOT NULL
            );

            CREATE TABLE IF NOT EXISTS sessions (
                id TEXT PRIMARY KEY,
                user_id TEXT NOT NULL,
                created_at INTEGER NOT NULL,
                expires_at INTEGER NOT NULL,
                FOREIGN KEY (user_id) REFERENCES users(id) ON DELETE CASCADE
            );

            CREATE TABLE IF NOT EXISTS jobs (
                id TEXT PRIMARY KEY,
                user_id TEXT NOT NULL,
                title TEXT NOT NULL,
                url TEXT NOT NULL,
                schedule_json TEXT NOT NULL,
                save_history INTEGER NOT NULL DEFAULT 1,
                enabled INTEGER NOT NULL DEFAULT 1,
                next_run_at INTEGER NULL,
                last_run_at INTEGER NULL,
                last_status TEXT NULL,
                last_http_code INTEGER NULL,
                created_at INTEGER NOT NULL,
                updated_at INTEGER NOT NULL,
                FOREIGN KEY (user_id) REFERENCES users(id) ON DELETE CASCADE
            );

            CREATE TABLE IF NOT EXISTS executions (
                id TEXT PRIMARY KEY,
                job_id TEXT NOT NULL,
                user_id TEXT NOT NULL,
                title TEXT NOT NULL,
                executed_at INTEGER NOT NULL,
                status TEXT NOT NULL,
                http_code INTEGER NULL,
                duration_ms INTEGER NOT NULL,
                message TEXT NOT NULL,
                response_headers TEXT NOT NULL,
                FOREIGN KEY (job_id) REFERENCES jobs(id) ON DELETE CASCADE,
                FOREIGN KEY (user_id) REFERENCES users(id) ON DELETE CASCADE
            );

            CREATE TABLE IF NOT EXISTS password_resets (
                id TEXT PRIMARY KEY,
                user_id TEXT NOT NULL,
                token_hash TEXT NOT NULL,
                expires_at INTEGER NOT NULL,
                used INTEGER NOT NULL DEFAULT 0,
                FOREIGN KEY (user_id) REFERENCES users(id) ON DELETE CASCADE
            );

            CREATE INDEX IF NOT EXISTS idx_sessions_user_id ON sessions(user_id);
            CREATE INDEX IF NOT EXISTS idx_jobs_user_id ON jobs(user_id);
            CREATE INDEX IF NOT EXISTS idx_jobs_due ON jobs(enabled, next_run_at);
            CREATE INDEX IF NOT EXISTS idx_executions_user_time ON executions(user_id, executed_at DESC);
            CREATE INDEX IF NOT EXISTS idx_executions_job_id ON executions(job_id);
            CREATE INDEX IF NOT EXISTS idx_password_resets_token ON password_resets(token_hash);
            ",
        )?;

        Ok(Self {
            conn: Arc::new(Mutex::new(conn)),
        })
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Connection> {
        self.conn.lock().expect("database mutex poisoned")
    }

    pub fn create_user(
        &self,
        id: &str,
        name: &str,
        email: &str,
        password_hash: &str,
        password_salt: &str,
        created_at: i64,
    ) -> Result<(), rusqlite::Error> {
        let conn = self.lock();
        conn.execute(
            "INSERT INTO users (id, name, email, password_hash, password_salt, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![id, name, email, password_hash, password_salt, created_at],
        )?;
        Ok(())
    }

    pub fn find_user_by_email(&self, email: &str) -> Result<Option<UserRow>, rusqlite::Error> {
        let conn = self.lock();
        conn.query_row(
            "SELECT id, name, email, password_hash, password_salt, created_at
             FROM users WHERE lower(email) = lower(?1)",
            params![email],
            |row| {
                Ok(UserRow {
                    id: row.get(0)?,
                    name: row.get(1)?,
                    email: row.get(2)?,
                    password_hash: row.get(3)?,
                    password_salt: row.get(4)?,
                    created_at: row.get(5)?,
                })
            },
        )
        .optional()
    }

    pub fn create_session(
        &self,
        session_id: &str,
        user_id: &str,
        created_at: i64,
        expires_at: i64,
    ) -> Result<(), rusqlite::Error> {
        let conn = self.lock();
        conn.execute(
            "INSERT INTO sessions (id, user_id, created_at, expires_at)
             VALUES (?1, ?2, ?3, ?4)",
            params![session_id, user_id, created_at, expires_at],
        )?;
        Ok(())
    }

    pub fn find_user_by_session(
        &self,
        session_id: &str,
        now_ms: i64,
    ) -> Result<Option<UserRow>, rusqlite::Error> {
        let conn = self.lock();
        conn.query_row(
            "SELECT u.id, u.name, u.email, u.password_hash, u.password_salt, u.created_at
             FROM sessions s
             JOIN users u ON u.id = s.user_id
             WHERE s.id = ?1 AND s.expires_at > ?2",
            params![session_id, now_ms],
            |row| {
                Ok(UserRow {
                    id: row.get(0)?,
                    name: row.get(1)?,
                    email: row.get(2)?,
                    password_hash: row.get(3)?,
                    password_salt: row.get(4)?,
                    created_at: row.get(5)?,
                })
            },
        )
        .optional()
    }

    pub fn delete_session(&self, session_id: &str) -> Result<(), rusqlite::Error> {
        let conn = self.lock();
        conn.execute("DELETE FROM sessions WHERE id = ?1", params![session_id])?;
        Ok(())
    }

    pub fn delete_other_user_sessions(
        &self,
        user_id: &str,
        keep_session_id: &str,
    ) -> Result<(), rusqlite::Error> {
        let conn = self.lock();
        conn.execute(
            "DELETE FROM sessions WHERE user_id = ?1 AND id != ?2",
            params![user_id, keep_session_id],
        )?;
        Ok(())
    }

    pub fn update_user_email(&self, user_id: &str, new_email: &str) -> Result<(), rusqlite::Error> {
        let conn = self.lock();
        conn.execute(
            "UPDATE users SET email = ?1 WHERE id = ?2",
            params![new_email, user_id],
        )?;
        Ok(())
    }

    pub fn update_user_password(
        &self,
        user_id: &str,
        password_hash: &str,
        password_salt: &str,
    ) -> Result<(), rusqlite::Error> {
        let conn = self.lock();
        conn.execute(
            "UPDATE users SET password_hash = ?1, password_salt = ?2 WHERE id = ?3",
            params![password_hash, password_salt, user_id],
        )?;
        Ok(())
    }

    pub fn delete_user_cascade(&self, user_id: &str) -> Result<(), rusqlite::Error> {
        let mut conn = self.lock();
        let tx = conn.transaction()?;
        tx.execute("DELETE FROM executions WHERE user_id = ?1", params![user_id])?;
        tx.execute("DELETE FROM jobs WHERE user_id = ?1", params![user_id])?;
        tx.execute("DELETE FROM sessions WHERE user_id = ?1", params![user_id])?;
        tx.execute(
            "DELETE FROM password_resets WHERE user_id = ?1",
            params![user_id],
        )?;
        tx.execute("DELETE FROM users WHERE id = ?1", params![user_id])?;
        tx.commit()?;
        Ok(())
    }

    pub fn create_password_reset(
        &self,
        id: &str,
        user_id: &str,
        token_hash: &str,
        expires_at: i64,
    ) -> Result<(), rusqlite::Error> {
        let conn = self.lock();
        conn.execute(
            "INSERT INTO password_resets (id, user_id, token_hash, expires_at, used)
             VALUES (?1, ?2, ?3, ?4, 0)",
            params![id, user_id, token_hash, expires_at],
        )?;
        Ok(())
    }

    pub fn find_password_reset_by_hash(
        &self,
        token_hash: &str,
    ) -> Result<Option<PasswordResetRow>, rusqlite::Error> {
        let conn = self.lock();
        conn.query_row(
            "SELECT id, user_id, expires_at, used
             FROM password_resets WHERE token_hash = ?1",
            params![token_hash],
            |row| {
                let used: i64 = row.get(3)?;
                Ok(PasswordResetRow {
                    id: row.get(0)?,
                    user_id: row.get(1)?,
                    expires_at: row.get(2)?,
                    used: used != 0,
                })
            },
        )
        .optional()
    }

    pub fn complete_password_reset(
        &self,
        reset_id: &str,
        user_id: &str,
        password_hash: &str,
        password_salt: &str,
    ) -> Result<(), rusqlite::Error> {
        let mut conn = self.lock();
        let tx = conn.transaction()?;
        tx.execute(
            "UPDATE users SET password_hash = ?1, password_salt = ?2 WHERE id = ?3",
            params![password_hash, password_salt, user_id],
        )?;
        tx.execute(
            "UPDATE password_resets SET used = 1 WHERE id = ?1",
            params![reset_id],
        )?;
        tx.execute("DELETE FROM sessions WHERE user_id = ?1", params![user_id])?;
        tx.commit()?;
        Ok(())
    }

    pub fn list_jobs_for_user(&self, user_id: &str) -> Result<Vec<JobRow>, rusqlite::Error> {
        let conn = self.lock();
        let mut stmt = conn.prepare(
            "SELECT id, user_id, title, url, schedule_json, enabled, save_history,
                    next_run_at, last_run_at, last_status, last_http_code
             FROM jobs
             WHERE user_id = ?1
             ORDER BY created_at DESC",
        )?;
        let rows = stmt.query_map(params![user_id], row_to_job)?;
        rows.collect()
    }

    pub fn find_job_for_user(
        &self,
        job_id: &str,
        user_id: &str,
    ) -> Result<Option<JobRow>, rusqlite::Error> {
        let conn = self.lock();
        conn.query_row(
            "SELECT id, user_id, title, url, schedule_json, enabled, save_history,
                    next_run_at, last_run_at, last_status, last_http_code
             FROM jobs
             WHERE id = ?1 AND user_id = ?2",
            params![job_id, user_id],
            row_to_job,
        )
        .optional()
    }

    #[allow(clippy::too_many_arguments)]
    pub fn create_job(
        &self,
        id: &str,
        user_id: &str,
        title: &str,
        url: &str,
        schedule_json: &str,
        save_history: bool,
        enabled: bool,
        next_run_at: Option<i64>,
        now_ms: i64,
    ) -> Result<JobRow, rusqlite::Error> {
        let conn = self.lock();
        conn.execute(
            "INSERT INTO jobs (
                id, user_id, title, url, schedule_json, save_history, enabled,
                next_run_at, last_run_at, last_status, last_http_code, created_at, updated_at
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, NULL, NULL, NULL, ?9, ?9)",
            params![
                id,
                user_id,
                title,
                url,
                schedule_json,
                if save_history { 1 } else { 0 },
                if enabled { 1 } else { 0 },
                next_run_at,
                now_ms
            ],
        )?;
        Ok(JobRow {
            id: id.to_string(),
            user_id: user_id.to_string(),
            title: title.to_string(),
            url: url.to_string(),
            schedule_json: schedule_json.to_string(),
            enabled,
            save_history,
            next_run_at,
            last_run_at: None,
            last_status: None,
            last_http_code: None,
        })
    }

    #[allow(clippy::too_many_arguments)]
    pub fn update_job(
        &self,
        job_id: &str,
        user_id: &str,
        title: &str,
        url: &str,
        schedule_json: &str,
        save_history: bool,
        enabled: bool,
        next_run_at: Option<i64>,
        now_ms: i64,
    ) -> Result<Option<JobRow>, rusqlite::Error> {
        let conn = self.lock();
        let changed = conn.execute(
            "UPDATE jobs
             SET title = ?1, url = ?2, schedule_json = ?3, save_history = ?4,
                 enabled = ?5, next_run_at = ?6, updated_at = ?7
             WHERE id = ?8 AND user_id = ?9",
            params![
                title,
                url,
                schedule_json,
                if save_history { 1 } else { 0 },
                if enabled { 1 } else { 0 },
                next_run_at,
                now_ms,
                job_id,
                user_id
            ],
        )?;
        if changed == 0 {
            return Ok(None);
        }
        conn.query_row(
            "SELECT id, user_id, title, url, schedule_json, enabled, save_history,
                    next_run_at, last_run_at, last_status, last_http_code
             FROM jobs WHERE id = ?1 AND user_id = ?2",
            params![job_id, user_id],
            row_to_job,
        )
        .optional()
    }

    pub fn delete_job(&self, job_id: &str, user_id: &str) -> Result<bool, rusqlite::Error> {
        let mut conn = self.lock();
        let tx = conn.transaction()?;
        tx.execute(
            "DELETE FROM executions WHERE job_id = ?1 AND user_id = ?2",
            params![job_id, user_id],
        )?;
        let changed = tx.execute(
            "DELETE FROM jobs WHERE id = ?1 AND user_id = ?2",
            params![job_id, user_id],
        )?;
        tx.commit()?;
        Ok(changed > 0)
    }

    pub fn list_due_jobs(&self, now_ms: i64) -> Result<Vec<JobRow>, rusqlite::Error> {
        let conn = self.lock();
        let mut stmt = conn.prepare(
            "SELECT id, user_id, title, url, schedule_json, enabled, save_history,
                    next_run_at, last_run_at, last_status, last_http_code
             FROM jobs
             WHERE enabled = 1 AND next_run_at IS NOT NULL AND next_run_at <= ?1
             ORDER BY next_run_at ASC",
        )?;
        let rows = stmt.query_map(params![now_ms], row_to_job)?;
        rows.collect()
    }

    #[allow(clippy::too_many_arguments)]
    pub fn record_job_execution(
        &self,
        job: &JobRow,
        executed_at: i64,
        status: &str,
        http_code: Option<i64>,
        duration_ms: i64,
        message: &str,
        response_headers: &str,
        next_run_at: Option<i64>,
    ) -> Result<(), rusqlite::Error> {
        let mut conn = self.lock();
        let tx = conn.transaction()?;
        tx.execute(
            "UPDATE jobs
             SET last_run_at = ?1, last_status = ?2, last_http_code = ?3,
                 next_run_at = ?4, updated_at = ?1
             WHERE id = ?5",
            params![executed_at, status, http_code, next_run_at, job.id],
        )?;
        if job.save_history {
            let exec_id = uuid::Uuid::new_v4().to_string();
            tx.execute(
                "INSERT INTO executions (
                    id, job_id, user_id, title, executed_at, status, http_code,
                    duration_ms, message, response_headers
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
                params![
                    exec_id,
                    job.id,
                    job.user_id,
                    job.title,
                    executed_at,
                    status,
                    http_code,
                    duration_ms,
                    message,
                    response_headers
                ],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    pub fn list_history_for_user(
        &self,
        user_id: &str,
        limit: usize,
    ) -> Result<Vec<ExecutionRow>, rusqlite::Error> {
        let conn = self.lock();
        let mut stmt = conn.prepare(
            "SELECT id, title, executed_at, status, http_code, duration_ms, message, response_headers
             FROM executions
             WHERE user_id = ?1
             ORDER BY executed_at DESC
             LIMIT ?2",
        )?;
        let rows = stmt.query_map(params![user_id, limit as i64], |row| {
            Ok(ExecutionRow {
                id: row.get(0)?,
                title: row.get(1)?,
                executed_at: row.get(2)?,
                status: row.get(3)?,
                http_code: row.get(4)?,
                duration_ms: row.get(5)?,
                message: row.get(6)?,
                response_headers: row.get(7)?,
            })
        })?;
        rows.collect()
    }
}

fn row_to_job(row: &rusqlite::Row<'_>) -> Result<JobRow, rusqlite::Error> {
    let enabled: i64 = row.get(5)?;
    let save_history: i64 = row.get(6)?;
    Ok(JobRow {
        id: row.get(0)?,
        user_id: row.get(1)?,
        title: row.get(2)?,
        url: row.get(3)?,
        schedule_json: row.get(4)?,
        enabled: enabled != 0,
        save_history: save_history != 0,
        next_run_at: row.get(7)?,
        last_run_at: row.get(8)?,
        last_status: row.get(9)?,
        last_http_code: row.get(10)?,
    })
}
