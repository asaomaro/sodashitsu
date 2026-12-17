use crate::{Result, StudioError, relative_path, resolve_path, stat_identity};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

const MAX_BYTES: u64 = 1024 * 1024;
const MAX_ROOTS: usize = 8;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct MoveRow {
    pub from: String,
    pub to: String,
}

#[derive(Clone)]
struct CachedMoves {
    key: String,
    rows: Vec<MoveRow>,
    order: u64,
}

static CACHE: OnceLock<Mutex<(u64, HashMap<PathBuf, CachedMoves>)>> = OnceLock::new();

fn cache() -> &'static Mutex<(u64, HashMap<PathBuf, CachedMoves>)> {
    CACHE.get_or_init(|| Mutex::new((0, HashMap::new())))
}

fn validate_move_path(p: &str) -> bool {
    p.starts_with("videos/") && !p.split('/').any(|seg| seg == "..")
}

fn migration_rows(root: &Path) -> Result<Vec<MoveRow>> {
    let path = root.join(".yukkuri-studio/path-migrations.json");
    let st = match fs::symlink_metadata(&path) {
        Ok(st) => st,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            cache().lock().unwrap().1.remove(root);
            return Ok(Vec::new());
        }
        Err(e) => return Err(e.into()),
    };

    if st.is_file() && st.len() > MAX_BYTES {
        cache().lock().unwrap().1.remove(root);
        return Err(StudioError::new("移動履歴が大きすぎます"));
    }

    let key = if st.is_file() {
        Some(stat_identity(&st))
    } else {
        None
    };

    if let Some(ref k) = key {
        let guard = cache().lock().unwrap();
        if let Some(entry) = guard.1.get(root)
            && entry.key == *k
        {
            return Ok(entry.rows.clone());
        }
    }

    cache().lock().unwrap().1.remove(root);

    let text = match fs::read_to_string(&path) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(e.into()),
    };

    if text.len() as u64 > MAX_BYTES {
        return Err(StudioError::new("移動履歴が大きすぎます"));
    }

    let parsed: serde_json::Value = serde_json::from_str(&text)?;
    let arr = parsed
        .get("moves")
        .and_then(|v| v.as_array())
        .ok_or_else(|| StudioError::new("移動履歴が不正です"))?;

    let mut rows = Vec::with_capacity(arr.len());
    for row in arr {
        let from = row.get("from").and_then(|v| v.as_str());
        let to = row.get("to").and_then(|v| v.as_str());
        match (from, to) {
            (Some(f), Some(t)) if validate_move_path(f) && validate_move_path(t) => {
                rows.push(MoveRow {
                    from: f.to_owned(),
                    to: t.to_owned(),
                });
            }
            _ => return Err(StudioError::new("移動履歴のパスが不正です")),
        }
    }

    if let Some(ref k) = key {
        let after = fs::symlink_metadata(&path)?;
        if stat_identity(&after) != *k {
            return Err(StudioError::new("移動履歴が更新中です。再試行してください"));
        }
        let mut guard = cache().lock().unwrap();
        guard.0 += 1;
        let order = guard.0;
        guard.1.insert(
            root.to_path_buf(),
            CachedMoves {
                key: k.clone(),
                rows: rows.clone(),
                order,
            },
        );
        if guard.1.len() > MAX_ROOTS
            && let Some(oldest_key) = guard
                .1
                .iter()
                .min_by_key(|(_, v)| v.order)
                .map(|(k, _)| k.clone())
        {
            guard.1.remove(&oldest_key);
        }
    }

    Ok(rows)
}

pub fn migrated_path(root: &Path, input: &str) -> Result<String> {
    let rows = migration_rows(root)?;
    let p = Path::new(input);
    let absolute = p.is_absolute();
    let rel_buf = if absolute {
        relative_path(root, p)
    } else {
        PathBuf::from(input)
    };
    let rel = rel_buf.to_string_lossy();
    for row in &rows {
        if rel.as_ref() == row.from
            || (rel.starts_with(&row.from) && rel.as_bytes().get(row.from.len()) == Some(&b'/'))
        {
            let next = format!("{}{}", row.to, &rel[row.from.len()..]);
            if absolute {
                return Ok(resolve_path(root, &next).to_string_lossy().into_owned());
            } else {
                return Ok(next);
            }
        }
    }
    Ok(input.to_owned())
}
