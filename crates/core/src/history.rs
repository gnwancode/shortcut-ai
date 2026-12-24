//! SQLite-backed interaction history.
//!
//! Keeps the Python schema (same file, same table) and adds:
//! * a full `content` column so re-run no longer replays a 500-char preview
//! * FTS5 search with a LIKE fallback for exotic queries
//! * screen metadata (`source`, `app`, `title`, `url`)
//! * encrypted 24-hour thumbnails in a separate table
//! * ordering by row id (the old `created_at` sort mixed two date formats)

use std::path::Path;
use std::sync::Mutex;
use std::time::Duration;

use base64::Engine;
use rusqlite::{params, Connection, OptionalExtension};
use serde::Serialize;

use crate::error::Result;
use crate::secret;
use crate::util::truncate_chars;

const MAX_STORED_CHARS: usize = 200_000;
const PREVIEW_CHARS: usize = 500;
const SCHEMA_VERSION: i64 = 3;

#[derive(Debug, Clone, Serialize)]
pub struct HistoryItem {
    pub id: i64,
    pub action_id: String,
    pub content_preview: String,
    pub response_preview: String,
    pub source: String,
    pub app: String,
    pub title: String,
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
    pub source: String,
    pub app: String,
    pub title: String,
    pub url: String,
    pub provider: String,
    pub model: String,
    pub created_at: String,
    /// Base64 JPEG thumbnail (decrypted), or `None` when expired/disabled.
    pub thumb: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub struct HistoryMeta<'a> {
    pub source: &'a str,
    pub app: &'a str,
    pub title: &'a str,
    pub url: Option<&'a str>,
    /// Small JPEG thumbnail; encrypted with DPAPI before it is stored.
    pub thumb: Option<&'a [u8]>,
}

pub struct History {
    conn: Mutex<Connection>,
    fts: bool,
}

const SQLITE_PLAINTEXT_HEADER: &[u8; 16] = b"SQLite format 3\0";

impl History {
    /// Open (and automatically encrypt/migrate) the history database using the
    /// per-user key stored in the credential vault.
    pub fn open(path: &Path) -> Result<Self> {
        let key = secret::database_key().map_err(crate::error::Error::msg)?;
        Self::open_with_key(path, &key)
    }

    /// Open the encrypted database with an explicit raw hex key. Used by tests
    /// and by the migration path.
    pub fn open_with_key(path: &Path, key: &str) -> Result<Self> {
        validate_key(key)?;
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        migrate_plaintext_if_needed(path, key)?;
        let conn = open_encrypted(path, key)?;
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

    #[cfg(test)]
    pub fn save(
        &self,
        action_id: &str,
        content: &str,
        response: &str,
        provider: &str,
        model: &str,
    ) -> Result<i64> {
        self.save_with_meta(action_id, content, response, provider, model, None)
    }

    pub fn save_with_meta(
        &self,
        action_id: &str,
        content: &str,
        response: &str,
        provider: &str,
        model: &str,
        meta: Option<&HistoryMeta<'_>>,
    ) -> Result<i64> {
        let content = truncate_chars(content, MAX_STORED_CHARS);
        let response = truncate_chars(response, MAX_STORED_CHARS);
        let preview = truncate_chars(&content, PREVIEW_CHARS);

        let source = meta.map(|meta| meta.source).unwrap_or("");
        let app = meta.map(|meta| meta.app).unwrap_or("");
        let title = meta.map(|meta| meta.title).unwrap_or("");
        let url = meta.and_then(|meta| meta.url).unwrap_or("");
        let thumb = meta.and_then(|meta| meta.thumb);

        let conn = self.lock();
        let mut id = 0i64;

        for attempt in 0..3 {
            match conn.execute(
                "INSERT INTO interactions
                    (action_id, content, content_preview, response, provider, model,
                     source, app, title, url, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10,
                         strftime('%Y-%m-%dT%H:%M:%fZ','now'))",
                params![
                    action_id, content, preview, response, provider, model, source, app, title, url
                ],
            ) {
                Ok(_) => {
                    id = conn.last_insert_rowid();
                    break;
                }
                Err(rusqlite::Error::SqliteFailure(code, _))
                    if attempt < 2
                        && matches!(
                            code.code,
                            rusqlite::ErrorCode::DatabaseBusy | rusqlite::ErrorCode::DatabaseLocked
                        ) =>
                {
                    std::thread::sleep(Duration::from_millis(50 * (attempt as u64 + 1)));
                }
                Err(err) => return Err(err.into()),
            }
        }
        if id == 0 {
            return Err(crate::error::Error::msg("Database riwayat sedang sibuk"));
        }

        if let Some(thumb) = thumb {
            if let Some(encrypted) = secret::protect(thumb) {
                if let Err(err) = conn.execute(
                    "INSERT OR REPLACE INTO screen_thumbs (interaction_id, blob, expires_at)
                     VALUES (?1, ?2, strftime('%Y-%m-%dT%H:%M:%fZ','now','+24 hours'))",
                    params![id, encrypted],
                ) {
                    tracing::warn!(?err, "failed to store screen thumbnail");
                }
            } else {
                tracing::warn!("failed to encrypt screen thumbnail");
            }
        }

        Ok(id)
    }

    pub fn list(&self, limit: usize, offset: usize) -> Result<Vec<HistoryItem>> {
        let conn = self.lock();
        let mut statement = conn.prepare(
            "SELECT id, action_id, COALESCE(content_preview, '') AS content_preview,
                    substr(COALESCE(response, ''), 1, 500) AS response_preview,
                    COALESCE(source, '') AS source, COALESCE(app, '') AS app,
                    COALESCE(title, '') AS title,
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
        self.search_page(query, limit, 0)
    }

    pub fn search_page(
        &self,
        query: &str,
        limit: usize,
        offset: usize,
    ) -> Result<Vec<HistoryItem>> {
        let trimmed = query.trim();
        if trimmed.is_empty() {
            return Ok(Vec::new());
        }
        let conn = self.lock();
        let offset = offset as i64;

        if self.fts {
            let expression = fts_expression(trimmed);
            let result = conn.prepare(
                "SELECT i.id, i.action_id, COALESCE(i.content_preview, '') AS content_preview,
                        substr(COALESCE(i.response, ''), 1, 500) AS response_preview,
                        COALESCE(i.source, '') AS source, COALESCE(i.app, '') AS app,
                        COALESCE(i.title, '') AS title,
                        COALESCE(i.provider, '') AS provider, COALESCE(i.model, '') AS model,
                        COALESCE(i.created_at, '') AS created_at
                 FROM interactions_fts f
                 JOIN interactions i ON i.id = f.rowid
                 WHERE interactions_fts MATCH ?1
                 ORDER BY i.id DESC
                 LIMIT ?2 OFFSET ?3",
            );
            if let Ok(mut statement) = result {
                if let Ok(rows) =
                    statement.query_map(params![expression, limit as i64, offset], map_item)
                {
                    let items: Vec<HistoryItem> = rows.flatten().collect();
                    if !items.is_empty() || offset > 0 {
                        return Ok(items);
                    }
                }
            }
        }

        let pattern = format!("%{}%", escape_like(trimmed));
        let mut statement = conn.prepare(
            "SELECT id, action_id, COALESCE(content_preview, '') AS content_preview,
                    substr(COALESCE(response, ''), 1, 500) AS response_preview,
                    COALESCE(source, '') AS source, COALESCE(app, '') AS app,
                    COALESCE(title, '') AS title,
                    COALESCE(provider, '') AS provider, COALESCE(model, '') AS model,
                    COALESCE(created_at, '') AS created_at
             FROM interactions
             WHERE content LIKE ?1 ESCAPE '\\'
                OR content_preview LIKE ?1 ESCAPE '\\'
                OR response LIKE ?1 ESCAPE '\\'
             ORDER BY id DESC
             LIMIT ?2 OFFSET ?3",
        )?;
        let rows = statement.query_map(params![pattern, limit as i64, offset], map_item)?;
        Ok(rows.flatten().collect())
    }

    pub fn get(&self, id: i64) -> Result<Option<HistoryDetail>> {
        let conn = self.lock();
        let detail = conn
            .query_row(
                "SELECT id, action_id, COALESCE(content, content_preview, '') AS content,
                        COALESCE(content_preview, '') AS content_preview,
                        COALESCE(response, '') AS response,
                        COALESCE(source, '') AS source, COALESCE(app, '') AS app,
                        COALESCE(title, '') AS title, COALESCE(url, '') AS url,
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
                        source: row.get(5)?,
                        app: row.get(6)?,
                        title: row.get(7)?,
                        url: row.get(8)?,
                        provider: row.get(9)?,
                        model: row.get(10)?,
                        created_at: row.get(11)?,
                        thumb: None,
                    })
                },
            )
            .optional()?;

        let Some(mut detail) = detail else {
            return Ok(None);
        };

        let encrypted: Option<Vec<u8>> = conn
            .query_row(
                "SELECT blob FROM screen_thumbs
                 WHERE interaction_id = ?1
                   AND expires_at > strftime('%Y-%m-%dT%H:%M:%fZ','now')",
                params![id],
                |row| row.get(0),
            )
            .optional()?;

        if let Some(encrypted) = encrypted {
            if let Some(plain) = secret::unprotect(&encrypted) {
                detail.thumb = Some(base64::engine::general_purpose::STANDARD.encode(plain));
            }
        }

        Ok(Some(detail))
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

    pub fn cleanup_thumbs(&self) -> Result<usize> {
        let conn = self.lock();
        let changed = conn.execute(
            "DELETE FROM screen_thumbs
             WHERE expires_at <= strftime('%Y-%m-%dT%H:%M:%fZ','now')",
            [],
        )?;
        Ok(changed)
    }

    /// Delete interactions older than `days`. Zero keeps history forever.
    pub fn cleanup_older_than(&self, days: u32) -> Result<usize> {
        if days == 0 {
            return Ok(0);
        }
        let conn = self.lock();
        let modifier = format!("-{days} days");
        let changed = conn.execute(
            "DELETE FROM interactions
             WHERE created_at < strftime('%Y-%m-%dT%H:%M:%fZ','now', ?1)",
            params![modifier],
        )?;
        Ok(changed)
    }

    /// Remove only the encrypted screen previews, keeping the text history.
    pub fn clear_thumbs(&self) -> Result<usize> {
        let conn = self.lock();
        let changed = conn.execute("DELETE FROM screen_thumbs", [])?;
        Ok(changed)
    }

    #[cfg(test)]
    pub fn count_thumbs(&self) -> Result<usize> {
        let conn = self.lock();
        let count: i64 =
            conn.query_row("SELECT COUNT(*) FROM screen_thumbs", [], |row| row.get(0))?;
        Ok(count as usize)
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
                    COALESCE(source, '') AS source, COALESCE(app, '') AS app,
                    COALESCE(title, '') AS title, COALESCE(url, '') AS url,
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
                source: row.get(5)?,
                app: row.get(6)?,
                title: row.get(7)?,
                url: row.get(8)?,
                provider: row.get(9)?,
                model: row.get(10)?,
                created_at: row.get(11)?,
                thumb: None,
            })
        })?;
        Ok(rows.flatten().collect())
    }
}

fn validate_key(key: &str) -> Result<()> {
    if key.len() != 64 || !key.chars().all(|ch| ch.is_ascii_hexdigit()) {
        return Err(crate::error::Error::msg(
            "Kunci enkripsi riwayat tidak valid (harus 64 karakter hex)",
        ));
    }
    Ok(())
}

fn open_encrypted(path: &Path, key: &str) -> Result<Connection> {
    let conn = Connection::open(path)?;
    conn.busy_timeout(Duration::from_secs(5))?;
    conn.execute_batch(&format!("PRAGMA key = \"x'{key}'\";"))?;
    // First real query validates the key / database format.
    conn.query_row("SELECT count(*) FROM sqlite_master", [], |row| {
        row.get::<_, i64>(0)
    })?;
    let _ = conn.execute_batch("PRAGMA journal_mode=WAL; PRAGMA foreign_keys=ON;");
    Ok(conn)
}

fn sql_string(value: &str) -> String {
    value.replace('\'', "''")
}

fn is_plaintext_database(path: &Path) -> bool {
    use std::io::Read;
    let Ok(mut file) = std::fs::File::open(path) else {
        return false;
    };
    let mut header = [0u8; 16];
    file.read_exact(&mut header).is_ok() && &header == SQLITE_PLAINTEXT_HEADER
}

/// Upgrades a legacy plaintext `history.db` to SQLCipher using the canonical
/// `sqlcipher_export` flow. The original is only replaced after the encrypted
/// copy has been verified, and no plaintext copy is left behind on success.
fn migrate_plaintext_if_needed(path: &Path, key: &str) -> Result<()> {
    if !path.exists() || !is_plaintext_database(path) {
        return Ok(());
    }
    let tmp = path.with_extension("db.enc.tmp");
    let _ = std::fs::remove_file(&tmp);
    let cleanup_tmp = |tmp: &Path| {
        let _ = std::fs::remove_file(tmp);
        let _ = std::fs::remove_file(format!("{}-wal", tmp.display()));
        let _ = std::fs::remove_file(format!("{}-shm", tmp.display()));
    };
    cleanup_tmp(&tmp);

    let result = (|| -> Result<()> {
        let source = Connection::open(path)?;
        source.busy_timeout(Duration::from_secs(5))?;
        let _ = source.execute_batch("PRAGMA wal_checkpoint(TRUNCATE);");
        source.execute_batch(&format!(
            "ATTACH DATABASE '{}' AS encrypted KEY \"x'{}'\";",
            sql_string(&tmp.to_string_lossy()),
            key
        ))?;
        source.execute_batch("SELECT sqlcipher_export('encrypted');")?;
        source.execute_batch("DETACH DATABASE encrypted;")?;
        source.execute_batch("PRAGMA wal_checkpoint(TRUNCATE);")?;
        drop(source);

        // Verify the encrypted copy before replacing the original.
        let check = open_encrypted(&tmp, key)?;
        let count: i64 =
            check.query_row("SELECT count(*) FROM interactions", [], |row| row.get(0))?;
        let _ = check.execute_batch("PRAGMA wal_checkpoint(TRUNCATE);");
        drop(check);
        tracing::info!(rows = count, "encrypted legacy history database");

        let backup = path.with_extension("db.plain.bak");
        let _ = std::fs::remove_file(&backup);
        std::fs::rename(path, &backup)?;
        if let Err(error) = std::fs::rename(&tmp, path) {
            let _ = std::fs::rename(&backup, path);
            return Err(error.into());
        }
        let _ = std::fs::remove_file(&backup);
        for suffix in ["-wal", "-shm"] {
            let _ = std::fs::remove_file(format!("{}{}", path.display(), suffix));
            let _ = std::fs::remove_file(format!("{}{}", tmp.display(), suffix));
        }
        Ok(())
    })();

    if result.is_err() {
        cleanup_tmp(&tmp);
    }
    result
}

fn map_item(row: &rusqlite::Row<'_>) -> rusqlite::Result<HistoryItem> {
    Ok(HistoryItem {
        id: row.get(0)?,
        action_id: row.get(1)?,
        content_preview: row.get(2)?,
        response_preview: row.get(3)?,
        source: row.get(4)?,
        app: row.get(5)?,
        title: row.get(6)?,
        provider: row.get(7)?,
        model: row.get(8)?,
        created_at: row.get(9)?,
    })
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
            created_at TEXT NOT NULL DEFAULT (datetime('now')),
            content TEXT,
            source TEXT,
            app TEXT,
            title TEXT,
            url TEXT
        );
        CREATE INDEX IF NOT EXISTS idx_interactions_action_id ON interactions(action_id);
        CREATE INDEX IF NOT EXISTS idx_interactions_created_at ON interactions(created_at DESC);
        CREATE TABLE IF NOT EXISTS screen_thumbs (
            interaction_id INTEGER PRIMARY KEY,
            blob BLOB NOT NULL,
            expires_at TEXT NOT NULL,
            FOREIGN KEY(interaction_id) REFERENCES interactions(id) ON DELETE CASCADE
        );
        CREATE INDEX IF NOT EXISTS idx_screen_thumbs_expires ON screen_thumbs(expires_at);
        "#,
    )?;

    // Older Python/Rust databases are missing the additive columns.
    for (column, declaration) in [
        ("content", "TEXT"),
        ("source", "TEXT"),
        ("app", "TEXT"),
        ("title", "TEXT"),
        ("url", "TEXT"),
    ] {
        if !column_exists(conn, "interactions", column)? {
            conn.execute_batch(&format!(
                "ALTER TABLE interactions ADD COLUMN {column} {declaration};"
            ))?;
        }
    }
    conn.execute_batch("UPDATE interactions SET content = content_preview WHERE content IS NULL;")?;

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

fn column_exists(conn: &Connection, table: &str, column: &str) -> Result<bool> {
    let mut statement = conn.prepare(&format!("PRAGMA table_info({table})"))?;
    let columns = statement.query_map([], |row| row.get::<_, String>(1))?;
    let names: Vec<String> = columns.flatten().collect();
    Ok(names.iter().any(|name| name == column))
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
        let dir = unique_dir("rc-history");
        let history = History::open_with_key(&dir.join("history.db"), &test_key()).unwrap();
        (history, dir)
    }

    fn test_key() -> String {
        "0123456789abcdef".repeat(4)
    }

    /// Unique per test process and per call; removes leftovers from an earlier
    /// crashed run that happened to reuse the same PID.
    fn unique_dir(prefix: &str) -> std::path::PathBuf {
        use std::sync::atomic::{AtomicU64, Ordering};
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let dir = std::env::temp_dir().join(format!(
            "{prefix}-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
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
        let results = history.search("50%", 10).unwrap();
        assert_eq!(results.len(), 1);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn search_pages_do_not_overlap() {
        let (history, dir) = temp_history();
        for index in 0..4 {
            history
                .save(
                    "explain",
                    &format!("pagination token {index}"),
                    "answer",
                    "ollama",
                    "m",
                )
                .unwrap();
        }
        let first = history.search_page("pagination", 2, 0).unwrap();
        let second = history.search_page("pagination", 2, 2).unwrap();
        assert_eq!(first.len(), 2);
        assert_eq!(second.len(), 2);
        for item in &first {
            assert!(second.iter().all(|other| other.id != item.id));
        }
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
    fn screen_metadata_and_thumbnail_roundtrip() {
        let (history, dir) = temp_history();
        let thumb = b"fake-jpeg-thumbnail".to_vec();
        let id = history
            .save_with_meta(
                "screen_explain",
                "screen context",
                "answer",
                "opencode",
                "claude-haiku-5-5",
                Some(&HistoryMeta {
                    source: "screen",
                    app: "chrome.exe",
                    title: "Example",
                    url: Some("https://example.com"),
                    thumb: Some(&thumb),
                }),
            )
            .unwrap();

        let item = &history.list(10, 0).unwrap()[0];
        assert_eq!(item.source, "screen");
        assert_eq!(item.app, "chrome.exe");
        assert_eq!(item.title, "Example");

        let detail = history.get(id).unwrap().unwrap();
        assert_eq!(detail.source, "screen");
        assert_eq!(detail.url, "https://example.com");
        let encoded = detail.thumb.expect("thumbnail");
        let decoded = base64::engine::general_purpose::STANDARD
            .decode(encoded)
            .unwrap();
        assert_eq!(decoded, thumb);

        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn retention_cleanup_removes_old_rows() {
        let (history, dir) = temp_history();
        let old = history
            .save("explain", "old", "answer", "ollama", "m")
            .unwrap();
        let fresh = history
            .save("explain", "fresh", "answer", "ollama", "m")
            .unwrap();
        {
            let conn = history.lock();
            conn.execute(
                "UPDATE interactions SET created_at = '2000-01-01T00:00:00.000Z' WHERE id = ?1",
                params![old],
            )
            .unwrap();
        }
        assert_eq!(history.cleanup_older_than(7).unwrap(), 1);
        assert!(history.get(old).unwrap().is_none());
        assert!(history.get(fresh).unwrap().is_some());
        assert_eq!(history.cleanup_older_than(0).unwrap(), 0);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn expired_thumbnails_are_cleaned_and_cascade_on_delete() {
        let (history, dir) = temp_history();
        let thumb = b"thumb".to_vec();
        let id = history
            .save_with_meta(
                "screen_explain",
                "ctx",
                "answer",
                "opencode",
                "claude-haiku-5-5",
                Some(&HistoryMeta {
                    source: "screen",
                    app: "chrome.exe",
                    title: "Example",
                    url: None,
                    thumb: Some(&thumb),
                }),
            )
            .unwrap();
        assert_eq!(history.count_thumbs().unwrap(), 1);

        {
            let conn = history.lock();
            conn.execute(
                "UPDATE screen_thumbs SET expires_at = '2000-01-01T00:00:00.000Z' WHERE interaction_id = ?1",
                params![id],
            )
            .unwrap();
        }
        assert_eq!(history.cleanup_thumbs().unwrap(), 1);
        assert!(history.get(id).unwrap().unwrap().thumb.is_none());

        let id2 = history
            .save_with_meta(
                "screen_explain",
                "ctx",
                "answer",
                "opencode",
                "m",
                Some(&HistoryMeta {
                    source: "screen",
                    app: "chrome.exe",
                    title: "Example",
                    url: None,
                    thumb: Some(&thumb),
                }),
            )
            .unwrap();
        assert_eq!(history.count_thumbs().unwrap(), 1);
        assert!(history.delete(id2).unwrap());
        assert_eq!(history.count_thumbs().unwrap(), 0);

        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn migrates_python_schema_without_new_columns() {
        let dir = unique_dir("rc-history-legacy");
        let path = dir.join("history.db");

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

        let history = History::open_with_key(&path, &test_key()).unwrap();
        assert!(!is_plaintext_database(&path), "legacy DB must be encrypted");
        let detail = history.get(1).unwrap().unwrap();
        assert_eq!(detail.content, "old preview text");
        assert_eq!(detail.response, "old response");
        assert_eq!(detail.source, "");

        assert_eq!(history.search("preview", 10).unwrap().len(), 1);

        let id = history
            .save_with_meta(
                "screen_explain",
                "new text",
                "new response",
                "opencode",
                "m",
                Some(&HistoryMeta {
                    source: "screen",
                    app: "notepad.exe",
                    title: "note.txt",
                    url: None,
                    thumb: Some(b"thumb"),
                }),
            )
            .unwrap();
        assert!(id > 1);
        assert_eq!(history.get(id).unwrap().unwrap().content, "new text");
        assert_eq!(history.get(id).unwrap().unwrap().source, "screen");

        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn database_file_is_encrypted_and_requires_the_right_key() {
        let dir = unique_dir("rc-history-encrypted");
        let path = dir.join("history.db");
        {
            let history = History::open_with_key(&path, &test_key()).unwrap();
            history
                .save("explain", "rahasia negara", "jawaban", "ollama", "m")
                .unwrap();
        }
        assert!(!is_plaintext_database(&path));
        let bytes = std::fs::read(&path).unwrap();
        assert!(bytes.len() > 16);
        assert!(!bytes.windows(15).any(|w| w == b"SQLite format 3"));
        assert!(!bytes.windows(7).any(|w| w == b"rahasia"));

        let wrong_key = "fedcba9876543210".repeat(4);
        assert!(History::open_with_key(&path, &wrong_key).is_err());

        let reopened = History::open_with_key(&path, &test_key()).unwrap();
        let items = reopened.list(10, 0).unwrap();
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].action_id, "explain");
        let _ = std::fs::remove_dir_all(dir);
    }
}
