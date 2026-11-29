use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};
use std::time::{SystemTime, UNIX_EPOCH};

use base64::Engine;
use chrono::DateTime;
use image::RgbaImage;
use rusqlite::types::Value;
use rusqlite::{params, params_from_iter, Connection, OptionalExtension, Row};
use sha2::Digest;

use crate::models::{CapturedClip, ClipRow, SearchHit, Stats};
use crate::ranking::{score_hit, Weights};
use crate::search::{build_fts_expression, escape_like, make_snippet, parse_query};

const SCHEMA: &str = r#"
CREATE TABLE IF NOT EXISTS clips (
  id INTEGER PRIMARY KEY,
  created_at INTEGER NOT NULL,
  kind TEXT NOT NULL,
  text TEXT NOT NULL DEFAULT '',
  html TEXT,
  blob_hash TEXT,
  content_hash TEXT NOT NULL UNIQUE,
  source_app TEXT NOT NULL DEFAULT '',
  source_title TEXT,
  char_len INTEGER NOT NULL DEFAULT 0,
  paste_count INTEGER NOT NULL DEFAULT 0,
  last_pasted_at INTEGER,
  pinned INTEGER NOT NULL DEFAULT 0,
  blocked INTEGER NOT NULL DEFAULT 0
);

CREATE VIRTUAL TABLE IF NOT EXISTS clips_fts USING fts5(
  text, content='clips', content_rowid='id', tokenize='unicode61 remove_diacritics 2'
);
CREATE VIRTUAL TABLE IF NOT EXISTS clips_tri USING fts5(
  text, content='clips', content_rowid='id', tokenize='trigram'
);

CREATE TRIGGER IF NOT EXISTS clips_ai AFTER INSERT ON clips BEGIN
  INSERT INTO clips_fts(rowid, text) VALUES (new.id, new.text);
  INSERT INTO clips_tri(rowid, text) VALUES (new.id, new.text);
END;
CREATE TRIGGER IF NOT EXISTS clips_ad AFTER DELETE ON clips BEGIN
  INSERT INTO clips_fts(clips_fts, rowid, text) VALUES('delete', old.id, old.text);
  INSERT INTO clips_tri(clips_tri, rowid, text) VALUES('delete', old.id, old.text);
END;
CREATE TRIGGER IF NOT EXISTS clips_au AFTER UPDATE OF text ON clips BEGIN
  INSERT INTO clips_fts(clips_fts, rowid, text) VALUES('delete', old.id, old.text);
  INSERT INTO clips_tri(clips_tri, rowid, text) VALUES('delete', old.id, old.text);
  INSERT INTO clips_fts(rowid, text) VALUES (new.id, new.text);
  INSERT INTO clips_tri(rowid, text) VALUES (new.id, new.text);
END;

CREATE TABLE IF NOT EXISTS app_pastes (
  app TEXT PRIMARY KEY, count INTEGER NOT NULL DEFAULT 0
);
CREATE TABLE IF NOT EXISTS settings (key TEXT PRIMARY KEY, value TEXT NOT NULL);

CREATE INDEX IF NOT EXISTS idx_clips_created ON clips(created_at DESC);
CREATE INDEX IF NOT EXISTS idx_clips_app ON clips(source_app);
"#;

pub fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis()
        .min(i64::MAX as u128) as i64
}

pub fn blob_path(blobs_dir: impl AsRef<Path>, digest: &str) -> PathBuf {
    blobs_dir
        .as_ref()
        .join(&digest[..2.min(digest.len())])
        .join(format!("{digest}.png"))
}

#[derive(Clone, Debug, Default)]
pub struct ClipMetadata {
    pub created_at: Option<i64>,
    pub source_app: String,
    pub source_title: String,
    pub blocked: bool,
}

pub struct Store {
    conn: Mutex<Connection>,
    blobs_dir: PathBuf,
}

impl Store {
    pub fn open(db_path: impl AsRef<Path>, blobs_dir: impl AsRef<Path>) -> Result<Self, String> {
        let db_path = db_path.as_ref();
        let blobs_dir = blobs_dir.as_ref().to_path_buf();
        if let Some(parent) = db_path.parent() {
            fs::create_dir_all(parent).map_err(|error| error.to_string())?;
        }
        fs::create_dir_all(&blobs_dir).map_err(|error| error.to_string())?;
        let conn = Connection::open(db_path).map_err(|error| error.to_string())?;
        conn.pragma_update(None, "journal_mode", "WAL")
            .map_err(|error| error.to_string())?;
        conn.pragma_update(None, "synchronous", "NORMAL")
            .map_err(|error| error.to_string())?;
        conn.execute_batch(SCHEMA)
            .map_err(|error| error.to_string())?;
        Ok(Self {
            conn: Mutex::new(conn),
            blobs_dir,
        })
    }

    pub fn object_names(&self) -> Result<Vec<String>, String> {
        let conn = self.conn();
        let mut statement = conn
            .prepare(
                "SELECT name FROM sqlite_master
                 WHERE type IN ('table', 'view', 'trigger') ORDER BY name",
            )
            .map_err(|error| error.to_string())?;
        let rows = statement
            .query_map([], |row| row.get::<_, String>(0))
            .map_err(|error| error.to_string())?;
        rows.collect::<Result<Vec<_>, _>>()
            .map_err(|error| error.to_string())
    }

    pub fn open_in_memory() -> Result<Self, String> {
        let root =
            std::env::temp_dir().join(format!("omoide-test-{}-{}", std::process::id(), now_ms()));
        Self::open(root.join("test.sqlite3"), root.join("blobs"))
    }

    pub fn checkpoint(&self) -> Result<(), String> {
        self.conn()
            .execute_batch("PRAGMA wal_checkpoint(TRUNCATE)")
            .map_err(|error| error.to_string())
    }

    fn conn(&self) -> MutexGuard<'_, Connection> {
        self.conn.lock().unwrap_or_else(|error| error.into_inner())
    }

    pub fn add(
        &self,
        clip: &CapturedClip,
        source_app: &str,
        source_title: &str,
        blocked: bool,
        created_at: Option<i64>,
    ) -> Result<Option<ClipRow>, String> {
        let blob_hash = match &clip.image {
            Some(image) => Some(self.save_image(image)?),
            None => None,
        };
        let digest = clip.content_hash();
        let now = created_at.unwrap_or_else(now_ms);
        let conn = self.conn();
        let changed = conn
            .execute(
                "INSERT OR IGNORE INTO clips
                 (created_at, kind, text, html, blob_hash, content_hash,
                  source_app, source_title, char_len, blocked)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
                params![
                    now,
                    clip.kind,
                    clip.text,
                    clip.html,
                    blob_hash,
                    digest,
                    source_app,
                    source_title,
                    clip.text.chars().count() as i64,
                    i64::from(blocked),
                ],
            )
            .map_err(|error| error.to_string())?;
        if changed == 0 {
            return Ok(None);
        }
        let id = conn.last_insert_rowid();
        drop(conn);
        self.get(id)
    }

    pub fn add_many(
        &self,
        items: impl IntoIterator<Item = (CapturedClip, ClipMetadata)>,
    ) -> Result<usize, String> {
        let mut conn = self.conn();
        let transaction = conn.transaction().map_err(|error| error.to_string())?;
        let mut inserted = 0;
        for (clip, metadata) in items {
            let blob_hash = match &clip.image {
                Some(image) => Some(self.save_image(image)?),
                None => None,
            };
            let changed = transaction
                .execute(
                    "INSERT OR IGNORE INTO clips
                     (created_at, kind, text, html, blob_hash, content_hash,
                      source_app, source_title, char_len, blocked)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
                    params![
                        metadata.created_at.unwrap_or_else(now_ms),
                        clip.kind,
                        clip.text,
                        clip.html,
                        blob_hash,
                        clip.content_hash(),
                        metadata.source_app,
                        metadata.source_title,
                        clip.text.chars().count() as i64,
                        i64::from(metadata.blocked),
                    ],
                )
                .map_err(|error| error.to_string())?;
            inserted += usize::from(changed > 0);
        }
        transaction.commit().map_err(|error| error.to_string())?;
        Ok(inserted)
    }

    pub fn record_paste(&self, clip_id: i64) -> Result<(), String> {
        let conn = self.conn();
        let app: Option<String> = conn
            .query_row(
                "SELECT source_app FROM clips WHERE id = ?1",
                params![clip_id],
                |row| row.get(0),
            )
            .optional()
            .map_err(|error| error.to_string())?;
        let Some(app) = app else {
            return Ok(());
        };
        let now = now_ms();
        conn.execute(
            "UPDATE clips SET paste_count = paste_count + 1, last_pasted_at = ?1 WHERE id = ?2",
            params![now, clip_id],
        )
        .map_err(|error| error.to_string())?;
        conn.execute(
            "INSERT INTO app_pastes(app, count) VALUES (?1, 1)
             ON CONFLICT(app) DO UPDATE SET count = count + 1",
            params![app],
        )
        .map_err(|error| error.to_string())?;
        Ok(())
    }

    pub fn pin(&self, clip_id: i64, pinned: bool) -> Result<(), String> {
        self.conn()
            .execute(
                "UPDATE clips SET pinned = ?1 WHERE id = ?2",
                params![i64::from(pinned), clip_id],
            )
            .map_err(|error| error.to_string())?;
        Ok(())
    }

    pub fn delete(&self, clip_id: i64) -> Result<(), String> {
        self.conn()
            .execute("DELETE FROM clips WHERE id = ?1", params![clip_id])
            .map_err(|error| error.to_string())?;
        Ok(())
    }

    pub fn get(&self, clip_id: i64) -> Result<Option<ClipRow>, String> {
        let conn = self.conn();
        conn.query_row(
            "SELECT * FROM clips WHERE id = ?1",
            params![clip_id],
            to_clip,
        )
        .optional()
        .map_err(|error| error.to_string())
    }

    pub fn recent(&self, limit: usize) -> Result<Vec<ClipRow>, String> {
        let conn = self.conn();
        let mut statement = conn
            .prepare("SELECT * FROM clips ORDER BY created_at DESC LIMIT ?1")
            .map_err(|error| error.to_string())?;
        let rows = statement
            .query_map(params![limit as i64], to_clip)
            .map_err(|error| error.to_string())?;
        rows.collect::<Result<Vec<_>, _>>()
            .map_err(|error| error.to_string())
    }

    /// Return one page of recent clips and whether another page exists.
    pub fn recent_page(&self, limit: usize, offset: usize) -> Result<(Vec<ClipRow>, bool), String> {
        let end = offset.saturating_add(limit);
        let rows = self.recent(end.saturating_add(1))?;
        let has_more = rows.len() > end;
        let page = rows.into_iter().skip(offset).take(limit).collect();
        Ok((page, has_more))
    }

    pub fn all_apps(&self) -> Result<Vec<String>, String> {
        let conn = self.conn();
        let mut statement = conn
            .prepare(
                "SELECT DISTINCT source_app FROM clips
                 WHERE source_app <> '' ORDER BY source_app",
            )
            .map_err(|error| error.to_string())?;
        let rows = statement
            .query_map([], |row| row.get::<_, String>(0))
            .map_err(|error| error.to_string())?;
        rows.collect::<Result<Vec<_>, _>>()
            .map_err(|error| error.to_string())
    }

    pub fn stats(&self) -> Result<Stats, String> {
        let conn = self.conn();
        conn.query_row(
            "SELECT COUNT(*) AS total,
                    COALESCE(SUM(CASE WHEN kind='text' THEN 1 ELSE 0 END), 0) AS text_count,
                    COALESCE(SUM(CASE WHEN kind='image' THEN 1 ELSE 0 END), 0) AS image_count,
                    COALESCE(SUM(CASE WHEN blocked=1 THEN 1 ELSE 0 END), 0) AS blocked_count,
                    MIN(created_at) AS oldest
             FROM clips",
            [],
            |row| {
                let oldest: Option<i64> = row.get("oldest")?;
                Ok(Stats {
                    total: row.get("total")?,
                    text: row.get("text_count")?,
                    image: row.get("image_count")?,
                    blocked: row.get("blocked_count")?,
                    oldest_day: oldest.and_then(|value| {
                        DateTime::from_timestamp_millis(value)
                            .map(|date| date.date_naive().to_string())
                    }),
                })
            },
        )
        .map_err(|error| error.to_string())
    }

    pub fn search(
        &self,
        raw_query: &str,
        limit: usize,
        foreground_app: &str,
        now: i64,
        weights: Weights,
    ) -> Result<Vec<SearchHit>, String> {
        let (hits, _) = self.search_page(raw_query, limit, 0, foreground_app, now, weights)?;
        Ok(hits)
    }

    /// Return one page of ranked results and whether another page exists.
    ///
    /// The page size is also the ranking candidate budget, so every page of a
    /// paged request uses the same candidate set and ordering.
    pub fn search_page(
        &self,
        raw_query: &str,
        limit: usize,
        offset: usize,
        foreground_app: &str,
        now: i64,
        weights: Weights,
    ) -> Result<(Vec<SearchHit>, bool), String> {
        let query = parse_query(raw_query);
        let expression = build_fts_expression(&query.text);
        let mut candidates: HashMap<i64, (f64, bool)> = HashMap::new();
        let conn = self.conn();

        if let Some(expression) = expression {
            let mut statement = conn
                .prepare(
                    "SELECT rowid AS id, bm25(clips_fts) AS rank
                     FROM clips_fts WHERE clips_fts MATCH ?1
                     ORDER BY bm25(clips_fts) LIMIT 100",
                )
                .map_err(|error| error.to_string())?;
            let rows = statement.query_map(params![expression], |row| {
                Ok((row.get::<_, i64>(0)?, row.get::<_, f64>(1)?))
            });
            if let Ok(rows) = rows {
                for row in rows.flatten() {
                    candidates.insert(row.0, (row.1, false));
                }
            }
        }

        let needle = query.text.trim();
        if needle.chars().count() >= 3 && candidates.len() < limit * 2 {
            let pattern = format!("%{}%", escape_like(needle));
            // ESCAPE disables SQLite's trigram LIKE optimization, so only use it
            // when the query actually contains LIKE metacharacters.
            let needs_escape = needle
                .chars()
                .any(|character| matches!(character, '%' | '_' | '\\'));
            let sql = if needs_escape {
                "SELECT rowid AS id FROM clips_tri WHERE text LIKE ?1 ESCAPE '\\' LIMIT 100"
            } else {
                "SELECT rowid AS id FROM clips_tri WHERE text LIKE ?1 LIMIT 100"
            };
            let mut statement = conn.prepare(sql).map_err(|error| error.to_string())?;
            let rows = statement
                .query_map(params![pattern], |row| row.get::<_, i64>(0))
                .map_err(|error| error.to_string())?;
            for row in rows.flatten() {
                let entry = candidates.entry(row).or_insert((0.0, true));
                entry.1 = true;
            }
        }

        if candidates.is_empty() {
            return Ok((Vec::new(), false));
        }

        let ids: Vec<Value> = candidates.keys().map(|&id| Value::Integer(id)).collect();
        let mut clauses = vec![format!(
            "id IN ({})",
            std::iter::repeat_n("?", ids.len())
                .collect::<Vec<_>>()
                .join(",")
        )];
        let mut values = ids;
        if !query.apps.is_empty() {
            let app_clauses = query
                .apps
                .iter()
                .map(|_| "LOWER(source_app) LIKE ?".to_owned())
                .collect::<Vec<_>>()
                .join(" OR ");
            clauses.push(format!("({app_clauses})"));
            values.extend(
                query
                    .apps
                    .iter()
                    .map(|app| Value::Text(format!("%{}%", escape_like(app)))),
            );
        }
        if !query.kinds.is_empty() {
            clauses.push(format!(
                "kind IN ({})",
                std::iter::repeat_n("?", query.kinds.len())
                    .collect::<Vec<_>>()
                    .join(",")
            ));
            values.extend(query.kinds.iter().map(|kind| Value::Text(kind.clone())));
        }
        if let Some(days) = query.since_days {
            clauses.push("created_at >= ?".to_owned());
            values.push(Value::Integer(
                now.saturating_sub(days.saturating_mul(86_400_000)),
            ));
        }
        if query.pinned_only {
            clauses.push("pinned = 1".to_owned());
        }

        let sql = format!("SELECT * FROM clips WHERE {}", clauses.join(" AND "));
        let mut statement = conn.prepare(&sql).map_err(|error| error.to_string())?;
        let rows = statement
            .query_map(params_from_iter(values), to_clip)
            .map_err(|error| error.to_string())?;

        let mut hits = Vec::new();
        for row in rows.flatten() {
            let (fts_rank, substring) = candidates.get(&row.id).copied().unwrap_or((0.0, false));
            let score = score_hit(&row, fts_rank, substring, foreground_app, now, weights);
            hits.push(SearchHit {
                snippet: make_snippet(&row.text, &query.terms, 260),
                clip: row,
                score,
                terms: query.terms.clone(),
            });
        }
        hits.sort_by(|a, b| {
            b.score
                .total_cmp(&a.score)
                .then_with(|| b.clip.created_at.cmp(&a.clip.created_at))
        });
        let end = offset.saturating_add(limit);
        let has_more = hits.len() > end;
        let page = hits.into_iter().skip(offset).take(limit).collect();
        Ok((page, has_more))
    }

    pub fn cleanup(&self, retention_days: i64) -> Result<usize, String> {
        self.cleanup_with_now(retention_days, now_ms())
    }

    pub fn cleanup_with_now(&self, retention_days: i64, now: i64) -> Result<usize, String> {
        let cutoff = now.saturating_sub(retention_days.saturating_mul(86_400_000));
        let removed = self
            .conn()
            .execute("DELETE FROM clips WHERE created_at < ?1", params![cutoff])
            .map_err(|error| error.to_string())?;
        self.gc_blobs()?;
        Ok(removed)
    }

    pub fn gc_blobs(&self) -> Result<usize, String> {
        let used: HashSet<String> = {
            let conn = self.conn();
            let mut statement = conn
                .prepare("SELECT DISTINCT blob_hash FROM clips WHERE blob_hash IS NOT NULL")
                .map_err(|error| error.to_string())?;
            let rows = statement
                .query_map([], |row| row.get::<_, String>(0))
                .map_err(|error| error.to_string())?;
            rows.flatten().collect()
        };
        let mut removed = 0;
        let Ok(entries) = fs::read_dir(&self.blobs_dir) else {
            return Ok(0);
        };
        for folder in entries.flatten() {
            let Ok(files) = fs::read_dir(folder.path()) else {
                continue;
            };
            for file in files.flatten() {
                if !file.path().is_file() {
                    continue;
                }
                let digest = file
                    .file_name()
                    .to_string_lossy()
                    .split('.')
                    .next()
                    .unwrap_or_default()
                    .to_owned();
                if !used.contains(&digest) && fs::remove_file(file.path()).is_ok() {
                    removed += 1;
                }
            }
        }
        Ok(removed)
    }

    pub fn blob_data_url(&self, digest: Option<&str>) -> String {
        let Some(digest) = digest else {
            return String::new();
        };
        let Ok(data) = fs::read(blob_path(&self.blobs_dir, digest)) else {
            return String::new();
        };
        format!(
            "data:image/png;base64,{}",
            base64::engine::general_purpose::STANDARD.encode(data)
        )
    }

    fn save_image(&self, image: &RgbaImage) -> Result<String, String> {
        let mut buffer = Cursor::new(Vec::new());
        image
            .write_to(&mut buffer, image::ImageFormat::Png)
            .map_err(|error| error.to_string())?;
        let data = buffer.into_inner();
        let digest = format!("{:x}", sha2::Sha256::digest(&data));
        let path = blob_path(&self.blobs_dir, &digest);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|error| error.to_string())?;
        }
        if !path.exists() {
            fs::write(path, data).map_err(|error| error.to_string())?;
        }
        Ok(digest)
    }
}

fn to_clip(row: &Row<'_>) -> Result<ClipRow, rusqlite::Error> {
    Ok(ClipRow {
        id: row.get("id")?,
        created_at: row.get("created_at")?,
        kind: row.get("kind")?,
        text: row.get::<_, Option<String>>("text")?.unwrap_or_default(),
        html: row.get("html")?,
        blob_hash: row.get("blob_hash")?,
        source_app: row
            .get::<_, Option<String>>("source_app")?
            .unwrap_or_default(),
        source_title: row.get("source_title")?,
        char_len: row.get("char_len")?,
        paste_count: row.get("paste_count")?,
        last_pasted_at: row.get("last_pasted_at")?,
        pinned: row.get::<_, i64>("pinned")? != 0,
        blocked: row.get::<_, i64>("blocked")? != 0,
    })
}
