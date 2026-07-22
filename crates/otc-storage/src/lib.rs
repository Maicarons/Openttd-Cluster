//! Local snapshot store with SHA-256 and per-instance retention.

use anyhow::{Context, Result};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use tokio::fs;
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SnapshotMeta {
    pub id: Uuid,
    pub instance_id: Uuid,
    pub path: String,
    pub size_bytes: u64,
    pub checksum_sha256: String,
    pub created_at: DateTime<Utc>,
    pub note: Option<String>,
    pub engine: String,
}

#[derive(Debug, Clone)]
pub struct LocalSnapshotStore {
    root: PathBuf,
    index_path: PathBuf,
    keep_per_instance: usize,
}

impl LocalSnapshotStore {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        let root = root.into();
        Self {
            index_path: root.join("index.json"),
            root,
            keep_per_instance: 10,
        }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn with_retention(mut self, keep: usize) -> Self {
        self.keep_per_instance = keep.max(1);
        self
    }

    pub async fn ensure(&self) -> Result<()> {
        fs::create_dir_all(&self.root).await?;
        if !self.index_path.exists() {
            self.write_index(&[]).await?;
        }
        Ok(())
    }

    async fn read_index(&self) -> Result<Vec<SnapshotMeta>> {
        if !self.index_path.exists() {
            return Ok(vec![]);
        }
        let raw = fs::read_to_string(&self.index_path).await?;
        Ok(serde_json::from_str(&raw).unwrap_or_default())
    }

    async fn write_index(&self, items: &[SnapshotMeta]) -> Result<()> {
        fs::write(&self.index_path, serde_json::to_string_pretty(items)?).await?;
        Ok(())
    }

    pub async fn put(
        &self,
        instance_id: Uuid,
        source: &Path,
        note: Option<String>,
        engine: &str,
    ) -> Result<SnapshotMeta> {
        self.ensure().await?;
        let bytes = fs::read(source)
            .await
            .with_context(|| format!("read {}", source.display()))?;
        self.put_bytes(instance_id, &bytes, note, engine).await
    }

    pub async fn put_bytes(
        &self,
        instance_id: Uuid,
        bytes: &[u8],
        note: Option<String>,
        engine: &str,
    ) -> Result<SnapshotMeta> {
        self.ensure().await?;
        let id = Uuid::new_v4();
        let dest_dir = self.root.join(instance_id.to_string());
        fs::create_dir_all(&dest_dir).await?;
        let dest = dest_dir.join(format!("{id}.sav"));
        fs::write(&dest, bytes).await?;
        let mut hasher = Sha256::new();
        hasher.update(bytes);
        let meta = SnapshotMeta {
            id,
            instance_id,
            path: dest.display().to_string(),
            size_bytes: bytes.len() as u64,
            checksum_sha256: format!("{:x}", hasher.finalize()),
            created_at: Utc::now(),
            note,
            engine: engine.into(),
        };
        let mut index = self.read_index().await?;
        index.push(meta.clone());
        let mut mine: Vec<_> = index
            .iter()
            .filter(|s| s.instance_id == instance_id)
            .cloned()
            .collect();
        mine.sort_by_key(|s| s.created_at);
        while mine.len() > self.keep_per_instance {
            if let Some(old) = mine.first().cloned() {
                let _ = fs::remove_file(&old.path).await;
                index.retain(|s| s.id != old.id);
                mine.remove(0);
            }
        }
        self.write_index(&index).await?;
        Ok(meta)
    }

    pub async fn latest(&self, instance_id: Uuid) -> Result<Option<SnapshotMeta>> {
        let mut list = self.list(Some(instance_id)).await?;
        Ok(list.pop())
    }

    pub async fn latest_any(&self) -> Result<Option<SnapshotMeta>> {
        let mut list = self.list(None).await?;
        Ok(list.pop())
    }

    pub async fn list(&self, instance_id: Option<Uuid>) -> Result<Vec<SnapshotMeta>> {
        let mut index = self.read_index().await?;
        if let Some(id) = instance_id {
            index.retain(|s| s.instance_id == id);
        }
        index.sort_by_key(|s| s.created_at);
        Ok(index)
    }

    pub async fn get_path(&self, snapshot_id: Uuid) -> Result<PathBuf> {
        let index = self.read_index().await?;
        let item = index
            .into_iter()
            .find(|s| s.id == snapshot_id)
            .context("snapshot not found")?;
        Ok(PathBuf::from(item.path))
    }

    pub async fn load_bytes(&self, snapshot_id: Uuid) -> Result<Vec<u8>> {
        let path = self.get_path(snapshot_id).await?;
        Ok(fs::read(path).await?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[tokio::test]
    async fn put_bytes_and_retain() {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_millis();
        let dir = std::env::temp_dir().join(format!("otc-snap-{stamp}"));
        let _ = std::fs::remove_dir_all(&dir);
        let store = LocalSnapshotStore::new(&dir).with_retention(2);
        let id = Uuid::new_v4();
        store
            .put_bytes(id, b"save-1", Some("n1".into()), "openttd")
            .await
            .unwrap();
        store
            .put_bytes(id, b"save-2", None, "openttd")
            .await
            .unwrap();
        store
            .put_bytes(id, b"save-3", None, "openttd")
            .await
            .unwrap();
        let list = store.list(Some(id)).await.unwrap();
        assert_eq!(list.len(), 2);
        let latest = store.latest(id).await.unwrap().unwrap();
        let bytes = store.load_bytes(latest.id).await.unwrap();
        assert_eq!(bytes, b"save-3");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
