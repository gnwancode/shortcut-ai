//! SQLite-backed interaction history.
//!
//! Keeps the Python schema (same file, same table) and adds:
//! * a full `content` column so re-run no longer replays a 500-char preview
//! * FTS5 search with a LIKE fallback for exotic queries
//! * ordering by row id (the old `created_at` sort mixed two date formats)

use std::path::Path;
use std::sync::Mutex;
use std::time::Duration;

use rusqlite::{params, Connection, OptionalExtension};
use serde::Serialize;

use crate::error::Result;
use crate::util::truncate_chars;

const MAX_STORED_CHARS: usize = 200_000;
const PREVIEW_CHARS: usize = 500;
const SCHEMA_VERSION: i64 = 2;

#[derive(Debug, Clone, Serialize)]
pub struct HistoryItem {
    pub id: i64,
    pub action_id: String,
    pub content_preview: String,
    pub response_preview: String,
    pub provider: String,
    pub model: String,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct HistoryDetail {
    pub id: i64,
    pub action_id: String,
    pub content: String,
    pub content_preview: String,
    pub response: String,
    pub provider: String,
    pub model: String,
    pub created_at: String,
}

pub struct History {
    conn: Mutex<Connection>,
    fts: bool,
}

impl History {
    pub fn open(path: &Path) -> Result<Self> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let conn = Connection::open(path)?;
        conn.busy_timeout(Duration::from_secs(5))?;
        let _ = conn.execute_batch("PRAGMA journal_mode=WAL; PRAGMA foreign_keys=ON;");

        let fts = migrate(&conn)?;
        Ok(Self {
            conn: Mutex::new(conn),
            fts,
        })
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Connection> {
        self.conn
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// Fallback when the data directory is not writable.
    pub fn in_memory() -> Result<Self> {
        let conn = Connection::open_in_memory()?;
        let fts = migrate(&conn)?;
        Ok(Self {
            conn: Mutex::new(conn),
            fts,
        })
    }
}

fn migrate(conn: &Connection) -> Result<bool> {
    conn.execute_batch(
        r#"
            CREATE TABLE IF NOT EXISTS interactions (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                action_id TEXT NOT NULL,
                content_preview TEXT,
                response TEXT,
                provider TEXT,
                model TEXT,
                created_at TEXT NOT NULL DEFAULT (datetime('now'))
            );
            CREATE INDEX IF NOT EXISTS idx_interactions_action_id ON interactions(action_id);
            CREATE INDEX IF NOT EXISTS idx_interactions_created_at ON interactions(created_at DESC);
            "#,
    )?;

    // v2: full input column.
    let mut has_content = false;
    {
        let mut statement = conn.prepare("PRAGMA table_info(interactions)")?;
        let columns = statement.query_map([], |row| row.get::<_, String>(1))?;
        for column in columns.flatten() {
            if column == "content" {
                has_content = true;
            }
        }
    }
    if !has_content {
        conn.execute_batch("ALTER TABLE interactions ADD COLUMN content TEXT;")?;
        conn.execute_batch(
            "UPDATE interactions SET content = content_preview WHERE content IS NULL;",
        )?;
    }

    let version: i64 = conn
        .query_row("PRAGMA user_version", [], |row| row.get(0))
        .unwrap_or(0);

    let fts_ok = conn
            .execute_batch(
                r#"
                CREATE VIRTUAL TABLE IF NOT EXISTS interactions_fts USING fts5(
                    content,
                    content_preview,
                    response,
                    content='interactions',
                    content_rowid='id',
                    tokenize='unicode61'
                );
                CREATE TRIGGER IF NOT EXISTS interactions_ai AFTER INSERT ON interactions BEGIN
                    INSERT INTO interactions_fts(rowid, content, content_preview, response)
                    VALUES (new.id, new.content, new.content_preview, new.response);
                END;
                CREATE TRIGGER IF NOT EXISTS interactions_ad AFTER DELETE ON interactions BEGIN
                    INSERT INTO interactions_fts(interactions_fts, rowid, content, content_preview, response)
                    VALUES ('delete', old.id, old.content, old.content_preview, old.response);
                END;
                CREATE TRIGGER IF NOT EXISTS interactions_au AFTER UPDATE ON interactions BEGIN
                    INSERT INTO interactions_fts(interactions_fts, rowid, content, content_preview, response)
                    VALUES ('delete', old.id, old.content, old.content_preview, old.response);
                    INSERT INTO interactions_fts(rowid, content, content_preview, response)
                    VALUES (new.id, new.content, new.content_preview, new.response);
                END;
                "#,
            )
            .is_ok();

    if fts_ok && version < SCHEMA_VERSION {
        let _ = conn.execute(
            "INSERT INTO interactions_fts(interactions_fts) VALUES('rebuild')",
            [],
        );
        let _ = conn.execute_batch(&format!("PRAGMA user_version = {SCHEMA_VERSION};"));
    }

    if !fts_ok {
        tracing::warn!("SQLite FTS5 unavailable; falling back to LIKE search");
    }
    Ok(fts_ok)
}

impl History {
    pub fn save(
        &self,
        action_id: &str,
        content: &str,
        response: &str,
        provider: &str,
        model: &str,
    ) -> Result<i64> {
        let content = truncate_chars(content, MAX_STORED_CHARS);
        let response = truncate_chars(response, MAX_STORED_CHARS);
        let preview = truncate_chars(&content, PREVIEW_CHARS);

        let conn = self.lock();
        for attempt in 0..3 {
            match conn.execute(
                "INSERT INTO interactions (action_id, content, content_preview, response, provider, model, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, strftime('%Y-%m-%dT%H:%M:%fZ','now'))",
                params![action_id, content, preview, response, provider, model],
            ) {
                Ok(_) => return Ok(conn.last_insert_rowid()),
                Err(rusqlite::Error::SqliteFailure(code, _))
                    if attempt < 2 && code.code == rusqlite::ErrorCode::DatabaseBusy =>
                {
                    std::thread::sleep(Duration::from_millis(50 * (attempt as u64 + 1)));
                }
                Err(rusqlite::Error::SqliteFailure(code, _))
                    if attempt < 2 && code.code == rusqlite::ErrorCode::DatabaseLocked =>
                {
                    std::thread::sleep(Duration::from_millis(50 * (attempt as u64 + 1)));
                }
                Err(err) => return Err(err.into()),
            }
        }
        Err(crate::error::Error::msg("history database is busy"))
    }

    pub fn list(&self, limit: usize, offset: usize) -> Result<Vec<HistoryItem>> {
        let conn = self.lock();
        let mut statement = conn.prepare(
            "SELECT id, action_id, COALESCE(content_preview, '') AS content_preview,
                    substr(COALESCE(response, ''), 1, 500) AS response_preview,
                    COALESCE(provider, '') AS provider, COALESCE(model, '') AS model,
                    COALESCE(created_at, '') AS created_at
             FROM interactions
             ORDER BY id DESC
             LIMIT ?1 OFFSET ?2",
        )?;
        let rows = statement.query_map(params![limit as i64, offset as i64], map_item)?;
        Ok(rows.flatten().collect())
    }

    pub fn search(&self, query: &str, limit: usize) -> Result<Vec<HistoryItem>> {
        let trimmed = query.trim();
        if trimmed.is_empty() {
            return Ok(Vec::new());
        }
        let conn = self.lock();

        if self.fts {
            let expression = fts_expression(trimmed);
            let result = conn.prepare(
                "SELECT i.id, i.action_id, COALESCE(i.content_preview, '') AS content_preview,
                        substr(COALESCE(i.response, ''), 1, 500) AS response_preview,
                        COALESCE(i.provider, '') AS provider, COALESCE(i.model, '') AS model,
                        COALESCE(i.created_at, '') AS created_at
                 FROM interactions_fts f
                 JOIN interactions i ON i.id = f.rowid
                 WHERE interactions_fts MATCH ?1
                 ORDER BY i.id DESC
                 LIMIT ?2",
            );
            if let Ok(mut statement) = result {
                if let Ok(rows) = statement.query_map(params![expression, limit as i64], map_item) {
                    let items: Vec<HistoryItem> = rows.flatten().collect();
                    if !items.is_empty() {
                        return Ok(items);
                    }
                }
            }
        }

        let pattern = format!("%{}%", escape_like(trimmed));
        let mut statement = conn.prepare(
            "SELECT id, action_id, COALESCE(content_preview, '') AS content_preview,
                    substr(COALESCE(response, ''), 1, 500) AS response_preview,
                    COALESCE(provider, '') AS provider, COALESCE(model, '') AS model,
                    COALESCE(created_at, '') AS created_at
             FROM interactions
             WHERE content LIKE ?1 ESCAPE '\\'
                OR content_preview LIKE ?1 ESCAPE '\\'
                OR response LIKE ?1 ESCAPE '\\'
             ORDER BY id DESC
             LIMIT ?2",
        )?;
        let rows = statement.query_map(params![pattern, limit as i64], map_item)?;
        Ok(rows.flatten().collect())
    }

    pub fn get(&self, id: i64) -> Result<Option<HistoryDetail>> {
        let conn = self.lock();
        let detail = conn
            .query_row(
                "SELECT id, action_id, COALESCE(content, content_preview, '') AS content,
                        COALESCE(content_preview, '') AS content_preview,
                        COALESCE(response, '') AS response,
                        COALESCE(provider, '') AS provider, COALESCE(model, '') AS model,
                        COALESCE(created_at, '') AS created_at
                 FROM interactions WHERE id = ?1",
                params![id],
                |row| {
                    Ok(HistoryDetail {
                        id: row.get(0)?,
                        action_id: row.get(1)?,
                        content: row.get(2)?,
                        content_preview: row.get(3)?,
                        response: row.get(4)?,
                        provider: row.get(5)?,
                        model: row.get(6)?,
                        created_at: row.get(7)?,
                    })
                },
            )
            .optional()?;
        Ok(detail)
    }

    pub fn delete(&self, id: i64) -> Result<bool> {
        let conn = self.lock();
        let changed = conn.execute("DELETE FROM interactions WHERE id = ?1", params![id])?;
        Ok(changed > 0)
    }

    pub fn clear_all(&self) -> Result<usize> {
        let conn = self.lock();
        let changed = conn.execute("DELETE FROM interactions", [])?;
        Ok(changed)
    }

    pub fn get_many(&self, ids: &[i64]) -> Result<Vec<HistoryDetail>> {
        if ids.is_empty() {
            return Ok(Vec::new());
        }
        let conn = self.lock();
        let placeholders = vec!["?"; ids.len()].join(",");
        let sql = format!(
            "SELECT id, action_id, COALESCE(content, content_preview, '') AS content,
                    COALESCE(content_preview, '') AS content_preview,
                    COALESCE(response, '') AS response,
                    COALESCE(provider, '') AS provider, COALESCE(model, '') AS model,
                    COALESCE(created_at, '') AS created_at
             FROM interactions WHERE id IN ({placeholders})
             ORDER BY id DESC"
        );
        let mut statement = conn.prepare(&sql)?;
        let params = rusqlite::params_from_iter(ids.iter().copied());
        let rows = statement.query_map(params, |row| {
            Ok(HistoryDetail {
                id: row.get(0)?,
                action_id: row.get(1)?,
                content: row.get(2)?,
                content_preview: row.get(3)?,
                response: row.get(4)?,
                provider: row.get(5)?,
                model: row.get(6)?,
                created_at: row.get(7)?,
            })
        })?;
        Ok(rows.flatten().collect())
    }
}

fn map_item(row: &rusqlite::Row<'_>) -> rusqlite::Result<HistoryItem> {
    Ok(HistoryItem {
        id: row.get(0)?,
        action_id: row.get(1)?,
        content_preview: row.get(2)?,
        response_preview: row.get(3)?,
        provider: row.get(4)?,
        model: row.get(5)?,
        created_at: row.get(6)?,
    })
}

/// Quote every token so user input can never be parsed as FTS5 syntax.
fn fts_expression(query: &str) -> String {
    query
        .split_whitespace()
        .filter(|token| !token.is_empty())
        .map(|token| {
            let escaped = token.replace('"', "\"\"");
            format!("\"{escaped}\"*")
        })
        .collect::<Vec<_>>()
        .join(" AND ")
}

fn escape_like(value: &str) -> String {
    value
        .replace('\\', "\\\\")
        .replace('%', "\\%")
        .replace('_', "\\_")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_history() -> (History, std::path::PathBuf) {
        let dir = std::env::temp_dir().join(format!(
            "rc-history-{}-{}",
            std::process::id(),
            crate::util::jitter_ms(100_000)
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let history = History::open(&dir.join("history.db")).unwrap();
        (history, dir)
    }

    #[test]
    fn save_list_get_roundtrip_stores_full_content() {
        let (history, dir) = temp_history();
        let long = "x".repeat(900);
        let id = history
            .save("summarize", &long, "the answer", "ollama", "llama3.2")
            .unwrap();
        assert!(id > 0);

        let item = &history.list(10, 0).unwrap()[0];
        assert_eq!(item.content_preview.chars().count(), 500);

        let detail = history.get(id).unwrap().unwrap();
        assert_eq!(detail.content, long);
        assert_eq!(detail.response, "the answer");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn search_matches_content_and_response() {
        let (history, dir) = temp_history();
        history
            .save(
                "explain",
                "quantum entanglement",
                "spooky action",
                "ollama",
                "m",
            )
            .unwrap();
        history
            .save("explain", "regular text", "photo synthesis", "ollama", "m")
            .unwrap();

        assert_eq!(history.search("quantum", 10).unwrap().len(), 1);
        assert_eq!(history.search("spooky", 10).unwrap().len(), 1);
        assert_eq!(history.search("synthesis", 10).unwrap().len(), 1);
        assert_eq!(history.search("missing", 10).unwrap().len(), 0);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn like_wildcards_are_escaped() {
        let (history, dir) = temp_history();
        history
            .save("explain", "discount 50% today", "ok", "ollama", "m")
            .unwrap();
        history
            .save("explain", "nothing here", "ok", "ollama", "m")
            .unwrap();
        // A bare "%" must be treated literally, not as a wildcard.
        let results = history.search("50%", 10).unwrap();
        assert_eq!(results.len(), 1);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn delete_and_clear() {
        let (history, dir) = temp_history();
        let id = history.save("a", "b", "c", "ollama", "m").unwrap();
        assert!(history.delete(id).unwrap());
        assert!(!history.delete(id).unwrap());
        history.save("a", "b", "c", "ollama", "m").unwrap();
        assert_eq!(history.clear_all().unwrap(), 1);
        assert!(history.list(10, 0).unwrap().is_empty());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn timestamps_are_iso_utc() {
        let (history, dir) = temp_history();
        let id = history
            .save("explain", "text", "response", "ollama", "m")
            .unwrap();
        let created_at = history.get(id).unwrap().unwrap().created_at;
        assert!(created_at.contains('T'), "not ISO: {created_at}");
        assert!(created_at.ends_with('Z'), "not UTC: {created_at}");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn migrates_python_schema_without_content_column() {
        let dir = std::env::temp_dir().join(format!(
            "rc-history-legacy-{}-{}",
            std::process::id(),
            crate::util::jitter_ms(100_000)
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("history.db");

        // Exact shape written by the Python backend (no `content` column).
        {
            let conn = Connection::open(&path).unwrap();
            conn.execute_batch(
                "CREATE TABLE interactions (
                    id INTEGER PRIMARY KEY AUTOINCREMENT,
                    action_id TEXT NOT NULL,
                    content_preview TEXT,
                    response TEXT,
                    provider TEXT,
                    model TEXT,
                    created_at TEXT NOT NULL DEFAULT (datetime('now'))
                );",
            )
            .unwrap();
            conn.execute(
                "INSERT INTO interactions (action_id, content_preview, response, provider, model)
                 VALUES ('explain', 'old preview text', 'old response', 'ollama', 'llama3.2')",
                [],
            )
            .unwrap();
        }

        let history = History::open(&path).unwrap();
        let detail = history.get(1).unwrap().unwrap();
        assert_eq!(detail.content, "old preview text");
        assert_eq!(detail.response, "old response");

        // FTS index must be rebuilt for pre-existing rows.
        assert_eq!(history.search("preview", 10).unwrap().len(), 1);

        // New rows still work and store the full input.
        let id = history
            .save("summarize", "new text", "new response", "ollama", "m")
            .unwrap();
        assert!(id > 1);
        assert_eq!(history.get(id).unwrap().unwrap().content, "new text");

        let _ = std::fs::remove_dir_all(dir);
    }
}
