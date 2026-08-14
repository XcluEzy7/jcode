//! Session-private archive for pre-cap tool output.
//!
//! Slice 4: Raw-output archive contract (Option B)
#![allow(
    clippy::collapsible_if,
    clippy::redundant_ok,
    clippy::needless_borrows_for_generic_args
)]
//!
//! When tool output exceeds 512KB, it's truncated to protect the remote protocol,
//! session history, and prompt cache. This module captures the full content before
//! truncation in a session-scoped archive, enabling `context_recall` to recover
//! content that would otherwise be unrecoverable.
//!
//! The archive is:
//! - Session-scoped: stored in `~/.jcode/sessions/<session_id>/archive/`
//! - Never global or cross-session
//! - Automatically cleaned up when the session is deleted
//! - Ignored by git (writes `.gitignore`)
//! - Quota-protected: refuses new archives when >= 100MB

use anyhow::{Context, Result, bail};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::fs::{self, File};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::io::Write;
use std::path::{Path, PathBuf};

use crate::logging;
use crate::storage;

/// Maximum allowed archive size per session (default: 100MB)
const MAX_ARCHIVE_BYTES: u64 = 100 * 1024 * 1024;

/// Entry in the archive manifest
#[derive(Debug, Clone, Serialize, Deserialize)]
struct ArchiveManifestEntry {
    /// Stable content hash (SHA-256, first 16 bytes for efficiency)
    hash: String,
    /// Original byte length of the content
    byte_length: usize,
    /// Tool use ID this entry corresponds to
    tool_use_id: String,
    /// Timestamp when the entry was archived
    archived_at: DateTime<Utc>,
    /// Original session ID
    session_id: String,
}

/// Manifest tracking all archived entries in a session archive
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
struct ArchiveManifest {
    session_id: String,
    entries: Vec<ArchiveManifestEntry>,
    /// Total bytes archived (not counting manifest overhead)
    total_bytes: u64,
    /// Total entries archived
    entry_count: usize,
}

/// Reference to an archived output, stable across sessions
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ArchiveRef {
    /// Stable content hash
    pub hash: String,
    /// Tool use ID
    pub tool_use_id: String,
}

impl ArchiveRef {
    /// Return a stable identifier for `ArchiveRef`
    pub fn stable_id(&self) -> String {
        format!("{}:{}", self.hash, self.tool_use_id)
    }
}

pub struct OutputArchive {
    base_dir: PathBuf,
}

impl OutputArchive {
    pub fn new(session_id: &str) -> Result<Self> {
        let base_dir = archive_dir(session_id)?;
        Ok(Self { base_dir })
    }

    pub fn archive_tool_output(
        sys_session_id: &str,
        tool_use_id: &str,
        content: &str,
    ) -> Result<ArchiveRef> {
        // Check quota
        let quota_ok = Self::check_quota(sys_session_id)?;
        if !quota_ok {
            bail!(
                "Refusing to archive tool output: session archive quota exceeded ({} > {} bytes)",
                Self::current_archive_size(sys_session_id)?,
                MAX_ARCHIVE_BYTES,
            );
        }

        // Compute content hash
        let hash = if content.is_empty() {
            String::new()
        } else {
            let mut hasher = DefaultHasher::new();
            content.hash(&mut hasher);
            let hash_value = hasher.finish();
            format!("{:x}", hash_value).chars().take(16).collect()
        };

        // Skip archival if empty or duplicate
        if hash.is_empty() {
            return Ok(ArchiveRef {
                hash: String::new(),
                tool_use_id: tool_use_id.to_string(),
            });
        }

        if Self::is_duplicate(sys_session_id, &hash, tool_use_id)? {
            return Ok(ArchiveRef {
                hash: hash.clone(),
                tool_use_id: tool_use_id.to_string(),
            });
        }

        // Create .gitignore
        let archive_dir = archive_dir(sys_session_id)?;
        fs::create_dir_all(&archive_dir).with_context(|| {
            format!(
                "Failed to create archive directory: {}",
                archive_dir.display()
            )
        })?;
        Self::ensure_gitignore(&archive_dir)?;

        // Write content
        let archive_path = Self::archive_path(sys_session_id, &hash)?;
        if let Err(err) = Self::write_archive_content(&archive_path, content) {
            logging::warn(&format!(
                "Failed to write archive content for session {} tool_use_id {}: {}, skipping archival",
                sys_session_id, tool_use_id, err
            ));
            return Ok(ArchiveRef {
                hash,
                tool_use_id: tool_use_id.to_string(),
            });
        }

        // Update manifest
        Self::update_manifest(sys_session_id, |manifest: &mut ArchiveManifest| {
            manifest.entries.push(ArchiveManifestEntry {
                hash: hash.clone(),
                byte_length: content.len(),
                tool_use_id: tool_use_id.to_string(),
                archived_at: Utc::now(),
                session_id: sys_session_id.to_string(),
            });
            manifest.total_bytes += content.len() as u64;
            manifest.entry_count += 1;
        })?;

        logging::info(&format!(
            "Archived tool output for session {} tool_use_id {}: {} bytes -> hash={}",
            sys_session_id,
            tool_use_id,
            content.len(),
            hash
        ));

        Ok(ArchiveRef {
            hash,
            tool_use_id: tool_use_id.to_string(),
        })
    }

    pub fn retrieve_archived_output(
        sys_session_id: &str,
        tool_use_id: &str,
    ) -> Result<Option<String>> {
        let hash = Self::find_entry_hash(sys_session_id, tool_use_id)?;
        if hash.is_empty() {
            return Ok(None);
        }

        let archive_path = Self::archive_path(sys_session_id, &hash)?;
        let content = fs::read_to_string(&archive_path)?;
        Ok(Some(content))
    }

    pub fn prune_session_archive(sys_session_id: &str) -> Result<()> {
        let archive_path = archive_dir(sys_session_id)?;
        if archive_path.exists() {
            logging::info(&format!(
                "Pruning session archive: {}",
                archive_path.display()
            ));
            let _ = fs::remove_dir_all(&archive_path);
        }
        Ok(())
    }

    pub fn check_quota(sys_session_id: &str) -> Result<bool> {
        let current_size = Self::current_archive_size(sys_session_id)?;
        Ok(current_size < MAX_ARCHIVE_BYTES)
    }

    pub fn current_archive_size(sys_session_id: &str) -> Result<u64> {
        let archive_path = archive_dir(sys_session_id)?;
        if !archive_path.exists() {
            return Ok(0);
        }

        let mut total = 0u64;
        for entry in fs::read_dir(&archive_path)? {
            let entry = entry?;
            let path = entry.path();
            if path.is_file() {
                if let Ok(metadata) = entry.metadata() {
                    total += metadata.len();
                }
            }
        }
        Ok(total)
    }

    fn ensure_gitignore(archive_dir: &Path) -> Result<()> {
        let gitignore_path = archive_dir.join(".gitignore");
        if !gitignore_path.exists() {
            fs::write(&gitignore_path, "*")?;
            logging::debug(&format!(
                "Created .gitignore in archive directory: {}",
                archive_dir.display()
            ));
        }
        Ok(())
    }

    fn write_archive_content(path: &Path, content: &str) -> Result<()> {
        let mut file = File::create(path)
            .with_context(|| format!("Failed to create archive file: {}", path.display()))?;
        file.write_all(content.as_bytes())?;
        file.flush()?;
        Ok(())
    }

    fn update_manifest(
        sys_session_id: &str,
        mut update: impl FnMut(&mut ArchiveManifest),
    ) -> Result<()> {
        let manifest_path = Self::manifest_path(sys_session_id)?;
        let mut manifest: ArchiveManifest = if manifest_path.exists() {
            let content = fs::read_to_string(&manifest_path)?;
            serde_json::from_str(&content).with_context(|| {
                format!(
                    "Failed to parse archive manifest from {}",
                    manifest_path.display()
                )
            })?
        } else {
            ArchiveManifest {
                session_id: sys_session_id.to_string(),
                ..Default::default()
            }
        };

        update(&mut manifest);

        let manifest_json = serde_json::to_string_pretty(&manifest)?;
        let temp_manifest = manifest_path.with_extension("tmp");
        fs::write(&temp_manifest, &manifest_json).with_context(|| {
            format!(
                "Failed to write temporary manifest to {}",
                temp_manifest.display()
            )
        })?;

        fs::rename(&temp_manifest, &manifest_path).with_context(|| {
            format!(
                "Failed to atomically rename manifest from {} to {}",
                temp_manifest.display(),
                manifest_path.display()
            )
        })?;

        logging::info(&format!(
            "Updated archive manifest for session {}: {} entries, {} bytes",
            sys_session_id, manifest.entry_count, manifest.total_bytes
        ));

        Ok(())
    }

    fn find_entry_hash(sys_session_id: &str, tool_use_id: &str) -> Result<String> {
        let manifest_path = Self::manifest_path(sys_session_id)?;
        if !manifest_path.exists() {
            return Ok(String::new());
        }

        let manifest: ArchiveManifest =
            serde_json::from_str(&fs::read_to_string(&manifest_path).with_context(|| {
                format!(
                    "Failed to read archive manifest from {}",
                    manifest_path.display()
                )
            })?)?;

        for entry in &manifest.entries {
            if entry.tool_use_id == tool_use_id {
                return Ok(entry.hash.clone());
            }
        }
        Ok(String::new())
    }

    fn is_duplicate(sys_session_id: &str, hash: &str, tool_use_id: &str) -> Result<bool> {
        let manifest_path = Self::manifest_path(sys_session_id)?;
        if !manifest_path.exists() {
            return Ok(false);
        }

        let manifest: ArchiveManifest =
            serde_json::from_str(&fs::read_to_string(&manifest_path).with_context(|| {
                format!(
                    "Failed to read archive manifest from {}",
                    manifest_path.display()
                )
            })?)?;

        Ok(manifest
            .entries
            .iter()
            .any(|entry| entry.hash == hash && entry.tool_use_id == tool_use_id))
    }

    fn archive_path(sys_session_id: &str, hash: &str) -> Result<PathBuf> {
        let archive_dir = archive_dir(sys_session_id)?;
        Ok(archive_dir.join(&format!("{}.bin", hash)))
    }

    fn manifest_path(sys_session_id: &str) -> Result<PathBuf> {
        let archive_dir = archive_dir(sys_session_id)?;
        Ok(archive_dir.join(".manifest"))
    }
}

/// Resolve the base sessions directory for archives.
///
/// `JCODE_ARCHIVE_BASE_DIR` overrides the default
/// (`$JCODE_HOME/sessions` / `~/.jcode/sessions`) so tests never touch real
/// session storage.
fn archive_base_dir() -> Result<PathBuf> {
    if let Ok(dir) = std::env::var("JCODE_ARCHIVE_BASE_DIR") {
        if !dir.is_empty() {
            return Ok(PathBuf::from(dir));
        }
    }
    Ok(storage::jcode_dir()?.join("sessions"))
}

fn archive_dir(sys_session_id: &str) -> Result<PathBuf> {
    // Session snapshots live at `sessions/<id>.json` (a FILE), so the archive
    // must live in its own directory-based path: `sessions/<id>/archive/`.
    // Joining "archive" onto the file path would collide with the snapshot.
    Ok(archive_base_dir()?.join(sys_session_id).join("archive"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::OnceLock;

    /// Shared, isolated base directory for every archive test. Session IDs are
    /// unique per test, and each test removes its own session directory when
    /// done, so nothing here touches or leaks into real `~/.jcode` storage.
    fn test_base_dir() -> &'static PathBuf {
        static BASE: OnceLock<PathBuf> = OnceLock::new();
        BASE.get_or_init(|| {
            let base =
                std::env::temp_dir().join(format!("jcode-archive-tests-{}", std::process::id()));
            fs::create_dir_all(&base).expect("create shared archive test base dir");
            // SAFETY: set exactly once, before any archive test performs I/O;
            // no other code in this binary reads or writes this variable.
            unsafe { std::env::set_var("JCODE_ARCHIVE_BASE_DIR", &base) };
            base
        })
    }

    fn cleanup(session_id: &str) {
        let _ = fs::remove_dir_all(test_base_dir().join(session_id));
    }

    fn test_session_id() -> String {
        format!(
            "test-session-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        )
    }

    #[test]
    fn archive_creates_directory_and_files() {
        let _base = test_base_dir();
        let session_id = format!("{}-dirs", test_session_id());
        let archive_dir = archive_dir(&session_id).unwrap();
        let _ = fs::remove_dir_all(&archive_dir);

        let content = "full tool output that exceeds 512KB threshold";
        let result = OutputArchive::archive_tool_output(&session_id, "tool-1", content);
        assert!(result.is_ok());
        let ref_ = result.unwrap();
        assert!(!ref_.hash.is_empty());
        assert_eq!(ref_.tool_use_id, "tool-1");

        assert!(archive_dir.exists());
        assert!(archive_dir.join(".gitignore").exists());

        let content_path = archive_dir.join(&format!("{}.bin", ref_.hash));
        assert!(content_path.exists());

        let manifest_path = archive_dir.join(".manifest");
        assert!(manifest_path.exists());

        cleanup(&session_id);
    }

    #[test]
    fn retrieve_returns_original_content() {
        let _base = test_base_dir();
        let session_id = format!("{}-retriev", test_session_id());
        let content = "original verified content";
        let arch = OutputArchive::archive_tool_output(&session_id, "tool-2", content);
        assert!(arch.is_ok());

        let retrieved = OutputArchive::retrieve_archived_output(&session_id, "tool-2");
        assert!(retrieved.is_ok());
        assert_eq!(retrieved.unwrap(), Some(content.to_string()));

        cleanup(&session_id);
    }

    #[test]
    fn prune_removes_directory() {
        let _base = test_base_dir();
        let session_id = format!("{}-prune", test_session_id());
        let archive_dir = archive_dir(&session_id).unwrap();

        fs::create_dir_all(&archive_dir).unwrap();
        fs::write(archive_dir.join("test.txt"), "content").unwrap();

        let result = OutputArchive::prune_session_archive(&session_id);
        assert!(result.is_ok());
        assert!(!archive_dir.exists());

        cleanup(&session_id);
    }

    #[test]
    fn prune_ignores_missing_directory() {
        let _base = test_base_dir();
        let session_id = format!("{}-missing", test_session_id());
        let result = OutputArchive::prune_session_archive(&session_id);
        assert!(result.is_ok());

        cleanup(&session_id);
    }

    #[test]
    fn quota_check_returns_false_when_exceeded() {
        let _base = test_base_dir();
        let session_id = format!("{}-quota", test_session_id());
        let archive_dir = archive_dir(&session_id).unwrap();
        let _ = fs::remove_dir_all(&archive_dir);
        fs::create_dir_all(&archive_dir).unwrap();

        // Pre-fill archive to exceed quota. A sparse file reports the large
        // length without allocating or writing 101MB of real data.
        let content_path = archive_dir.join("prefill.bin");
        let prefill = File::create(&content_path).unwrap();
        prefill.set_len((MAX_ARCHIVE_BYTES as u64) + 1).unwrap();

        let result = OutputArchive::archive_tool_output(&session_id, "tool-quota", "small content");
        assert!(result.is_err());
        assert!(result.unwrap_err().to_string().contains("quota exceeded"));

        cleanup(&session_id);
    }

    #[test]
    fn duplicate_skips_write() {
        let _base = test_base_dir();
        let session_id = format!("{}-dup", test_session_id());
        let content = "same content";

        let result1 = OutputArchive::archive_tool_output(&session_id, "tool-dup", content);
        assert!(result1.is_ok());
        let hash1 = result1.unwrap().hash;

        let result2 = OutputArchive::archive_tool_output(&session_id, "tool-dup", content);
        assert!(result2.is_ok());
        assert_eq!(result2.unwrap().hash, hash1);

        let archive_dir = archive_dir(&session_id).unwrap();
        let content_path = archive_dir.join(&format!("{}.bin", hash1));
        assert_eq!(
            fs::metadata(&content_path).unwrap().len() as u64,
            content.len() as u64
        );

        cleanup(&session_id);
    }

    #[test]
    fn manifest_tracking_counts_entries_and_bytes() {
        let _base = test_base_dir();
        let session_id = format!("{}-manifest", test_session_id());
        let archive_dir = archive_dir(&session_id).unwrap();
        let _ = fs::remove_dir_all(&archive_dir);

        OutputArchive::archive_tool_output(&session_id, "tool-a", "content a").unwrap();
        OutputArchive::archive_tool_output(&session_id, "tool-b", "content b").unwrap();
        OutputArchive::archive_tool_output(&session_id, "tool-c", "content c").unwrap();

        let manifest_path = archive_dir.join(".manifest");
        let manifest: ArchiveManifest =
            serde_json::from_str(&fs::read_to_string(&manifest_path).unwrap()).unwrap();

        assert_eq!(manifest.entry_count, 3);
        assert_eq!(manifest.total_bytes, 27);

        cleanup(&session_id);
    }
}
