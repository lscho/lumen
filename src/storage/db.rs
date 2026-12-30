use chrono::Utc;
use rusqlite::Connection;
use rusqlite::params;
use std::fs;
use std::path::Path;
use std::path::PathBuf;
use uuid::Uuid;

use crate::canvas::CanvasScene;

#[derive(Debug, Clone)]
pub(crate) struct HistoryRecord {
    pub(crate) id: String,
    pub(crate) prompt: String,
    pub(crate) provider: String,
    pub(crate) model: String,
    pub(crate) quantity: usize,
    pub(crate) status: String,
    pub(crate) created_at: String,
    pub(crate) asset_path: Option<PathBuf>,
    pub(crate) favorite: bool,
}

pub(crate) struct Database {
    pub(crate) path: PathBuf,
}

impl Database {
    pub(crate) fn new(dir: &Path) -> Self {
        let _ = fs::create_dir_all(dir);
        let path = dir.join("workbench.sqlite3");
        let db = Self { path };
        db.init();
        db
    }

    pub(crate) fn init(&self) {
        if let Ok(conn) = Connection::open(&self.path) {
            let _ = conn.execute_batch(
                "PRAGMA journal_mode=WAL;
                 CREATE TABLE IF NOT EXISTS generation_batches (
                   id TEXT PRIMARY KEY, created_at TEXT NOT NULL, prompt TEXT NOT NULL,
                   provider TEXT NOT NULL, model TEXT NOT NULL, quantity INTEGER NOT NULL,
                   status TEXT NOT NULL, metadata_json TEXT NOT NULL,
                   favorite INTEGER NOT NULL DEFAULT 0
                 );
                 CREATE TABLE IF NOT EXISTS assets (
                   id TEXT PRIMARY KEY, batch_id TEXT NOT NULL, path TEXT NOT NULL,
                   width INTEGER NOT NULL, height INTEGER NOT NULL, created_at TEXT NOT NULL
                 );
                 CREATE TABLE IF NOT EXISTS canvas_documents (
                   id TEXT PRIMARY KEY, title TEXT NOT NULL, scene_json TEXT NOT NULL,
                   updated_at TEXT NOT NULL
                 );",
            );
            let _ = conn.execute(
                "ALTER TABLE generation_batches ADD COLUMN favorite INTEGER NOT NULL DEFAULT 0",
                [],
            );
        }
    }

    pub(crate) fn record_batch(
        &self,
        prompt: &str,
        provider: &str,
        model: &str,
        quantity: usize,
        assets: &[PathBuf],
    ) {
        let batch_id = Uuid::new_v4().to_string();
        if let Ok(conn) = Connection::open(&self.path) {
            let _ = conn.execute(
                "INSERT OR REPLACE INTO generation_batches
                 (id,created_at,prompt,provider,model,quantity,status,metadata_json)
                 VALUES (?1,?2,?3,?4,?5,?6,?7,?8)",
                params![
                    batch_id,
                    Utc::now().to_rfc3339(),
                    prompt,
                    provider,
                    model,
                    quantity as i64,
                    "succeeded",
                    r#"{"source":"workbench","local":true}"#,
                ],
            );
            for asset in assets {
                let _ = conn.execute(
                    "INSERT OR REPLACE INTO assets (id,batch_id,path,width,height,created_at)
                     VALUES (?1,?2,?3,?4,?5,?6)",
                    params![
                        Uuid::new_v4().to_string(),
                        batch_id,
                        asset.to_string_lossy().to_string(),
                        1536_i64,
                        1024_i64,
                        Utc::now().to_rfc3339(),
                    ],
                );
            }
        }
    }

    pub(crate) fn load_history(&self, query: &str, filter: &str) -> Vec<HistoryRecord> {
        let Ok(conn) = Connection::open(&self.path) else {
            return Vec::new();
        };
        let pattern = if query.trim().is_empty() {
            "%".to_string()
        } else {
            format!("%{}%", query.trim())
        };
        let Ok(mut statement) = conn.prepare(
            "SELECT g.id, g.prompt, g.provider, g.model, g.quantity, g.status, g.created_at,
                    MIN(a.path), g.favorite
             FROM generation_batches g
             LEFT JOIN assets a ON a.batch_id = g.id
             WHERE (g.prompt LIKE ?1 OR g.provider LIKE ?1 OR g.model LIKE ?1)
             AND (?2 = '全部'
                  OR (?2 = '已完成' AND g.status = 'succeeded')
                  OR (?2 = '进行中' AND g.status IN ('pending', 'processing'))
                  OR (?2 = '收藏' AND g.favorite = 1))
             GROUP BY g.id, g.prompt, g.provider, g.model, g.quantity, g.status,
                      g.created_at, g.favorite
             ORDER BY g.created_at DESC
             LIMIT 100",
        ) else {
            return Vec::new();
        };
        let Ok(rows) = statement.query_map(params![pattern, filter], |row| {
            let quantity = row.get::<_, i64>(4)?.max(0) as usize;
            let asset_path = row.get::<_, Option<String>>(7)?.map(PathBuf::from);
            Ok(HistoryRecord {
                id: row.get(0)?,
                prompt: row.get(1)?,
                provider: row.get(2)?,
                model: row.get(3)?,
                quantity,
                status: row.get(5)?,
                created_at: row.get(6)?,
                asset_path,
                favorite: row.get::<_, i64>(8).unwrap_or_default() != 0,
            })
        }) else {
            return Vec::new();
        };
        rows.filter_map(Result::ok).collect()
    }

    pub(crate) fn set_history_favorite(&self, id: &str, favorite: bool) {
        if let Ok(conn) = Connection::open(&self.path) {
            let _ = conn.execute(
                "UPDATE generation_batches SET favorite = ?1 WHERE id = ?2",
                params![favorite as i64, id],
            );
        }
    }

    pub(crate) fn batch_asset_paths(&self, batch_id: &str) -> Vec<PathBuf> {
        let Ok(conn) = Connection::open(&self.path) else {
            return Vec::new();
        };
        let Ok(mut statement) = conn.prepare(
            "SELECT path FROM assets WHERE batch_id = ?1 ORDER BY created_at ASC, rowid ASC",
        ) else {
            return Vec::new();
        };
        let Ok(rows) = statement.query_map(params![batch_id], |row| row.get::<_, String>(0)) else {
            return Vec::new();
        };
        rows.filter_map(Result::ok)
            .map(PathBuf::from)
            .filter(|path| path.is_file())
            .collect()
    }

    pub(crate) fn latest_batch_asset_paths(&self) -> Vec<PathBuf> {
        let Ok(conn) = Connection::open(&self.path) else {
            return Vec::new();
        };
        let Ok(mut statement) = conn.prepare(
            "SELECT a.path FROM assets a
             WHERE a.batch_id = (
                 SELECT id FROM generation_batches ORDER BY created_at DESC LIMIT 1
             )
             ORDER BY a.created_at ASC, a.rowid ASC LIMIT 12",
        ) else {
            return Vec::new();
        };
        let Ok(rows) = statement.query_map([], |row| row.get::<_, String>(0)) else {
            return Vec::new();
        };
        rows.filter_map(Result::ok)
            .map(PathBuf::from)
            .filter(|path| path.is_file())
            .collect()
    }

    /// 筛选胶囊计数：[全部, 已完成, 进行中, 收藏]。
    pub(crate) fn history_filter_counts(&self) -> [usize; 4] {
        let Ok(conn) = Connection::open(&self.path) else {
            return [0; 4];
        };
        let count = |sql: &str| {
            conn.query_row(sql, [], |row| row.get::<_, i64>(0))
                .unwrap_or(0)
                .max(0) as usize
        };
        [
            count("SELECT COUNT(*) FROM generation_batches"),
            count("SELECT COUNT(*) FROM generation_batches WHERE status = 'succeeded'"),
            count(
                "SELECT COUNT(*) FROM generation_batches WHERE status IN ('pending', 'processing')",
            ),
            count("SELECT COUNT(*) FROM generation_batches WHERE favorite = 1"),
        ]
    }

    pub(crate) fn load_canvas_scene(&self) -> Option<CanvasScene> {
        let conn = Connection::open(&self.path).ok()?;
        let scene_json: String = conn
            .query_row(
                "SELECT scene_json FROM canvas_documents ORDER BY updated_at DESC LIMIT 1",
                [],
                |row| row.get(0),
            )
            .ok()?;
        serde_json::from_str(&scene_json).ok()
    }

    pub(crate) fn save_canvas_scene(&self, scene: &CanvasScene) {
        let Ok(conn) = Connection::open(&self.path) else {
            return;
        };
        let Ok(scene_json) = serde_json::to_string(scene) else {
            return;
        };
        let _ = conn.execute(
            "INSERT OR REPLACE INTO canvas_documents (id,title,scene_json,updated_at)
             VALUES (?1,?2,?3,?4)",
            params![
                "default-canvas",
                "Lumen 创作画布",
                scene_json,
                Utc::now().to_rfc3339(),
            ],
        );
    }
}
