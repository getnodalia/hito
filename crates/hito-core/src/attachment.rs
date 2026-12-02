// SPDX-License-Identifier: MIT OR Apache-2.0
//! Files attached to a task: what the sealed task content records about each one.
//!
//! The file itself is encrypted on the sender's device with its own key and stored by the server
//! as bytes it cannot read. The key, the name and the type travel inside the task's sealed
//! content, so only people who can open the task can open its files.

use serde::{Deserialize, Serialize};

use crate::limits::{ATTACHMENTS_PER_TASK_MAX, ATTACHMENT_NAME_MAX};
use crate::validate::ValidationError;

/// One file attached to a task.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Attachment {
    /// The id the server gave the encrypted upload.
    pub file: i64,
    /// The name it had on the sender's computer, without folders.
    pub name: String,
    /// Its size before encryption, in bytes.
    pub size: u64,
    /// Its media type when known (`image/png`), else empty.
    #[serde(default)]
    pub mime: String,
    /// The AES-256-GCM key, base64.
    pub key: String,
}

/// A name that is safe to show and to save under: no folders, no control characters, none of the
/// characters Windows refuses, no leading dots.
pub fn safe_file_name(name: &str) -> String {
    let base = name.rsplit(['/', '\\']).next().unwrap_or(name);
    let cleaned: String = base
        .chars()
        .filter(|c| !c.is_control() && !matches!(c, ':' | '*' | '?' | '"' | '<' | '>' | '|'))
        .take(ATTACHMENT_NAME_MAX)
        .collect();
    let cleaned = cleaned.trim().trim_start_matches('.').trim();
    if cleaned.is_empty() {
        "file".to_owned()
    } else {
        cleaned.to_owned()
    }
}

/// Tidy a task's attachments: safe names, no repeated file, at most
/// [`ATTACHMENTS_PER_TASK_MAX`], and every key the length of a base64 256-bit key.
pub fn checked(values: &[Attachment]) -> Result<Vec<Attachment>, ValidationError> {
    if values.len() > ATTACHMENTS_PER_TASK_MAX {
        return Err(ValidationError::TooLong {
            field: "attachments",
            max: ATTACHMENTS_PER_TASK_MAX,
        });
    }
    let mut out: Vec<Attachment> = Vec::with_capacity(values.len());
    for a in values {
        if out.iter().any(|b| b.file == a.file) {
            continue;
        }
        if a.file <= 0 || a.key.len() != 44 || a.mime.chars().count() > 127 {
            return Err(ValidationError::BadCharacters {
                field: "attachments",
            });
        }
        out.push(Attachment {
            file: a.file,
            name: safe_file_name(&a.name),
            size: a.size,
            mime: a.mime.clone(),
            key: a.key.clone(),
        });
    }
    Ok(out)
}

/// A size for people: `840 B`, `12.4 KB`, `3.1 MB`.
pub fn human_size(bytes: u64) -> String {
    const UNITS: [&str; 4] = ["KB", "MB", "GB", "TB"];
    if bytes < 1000 {
        return format!("{bytes} B");
    }
    let mut value = bytes as f64 / 1000.0;
    let mut unit = 0;
    while value >= 1000.0 && unit + 1 < UNITS.len() {
        value /= 1000.0;
        unit += 1;
    }
    let unit = UNITS.get(unit).copied().unwrap_or("TB");
    if value >= 100.0 {
        format!("{value:.0} {unit}")
    } else {
        format!("{value:.1} {unit}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(id: i64, name: &str) -> Attachment {
        Attachment {
            file: id,
            name: name.into(),
            size: 10,
            mime: String::new(),
            key: "A".repeat(44),
        }
    }

    #[test]
    fn names_lose_their_folders_and_odd_characters() {
        assert_eq!(safe_file_name("../../etc/passwd"), "passwd");
        assert_eq!(safe_file_name("C:\\Users\\a\\plan?.pdf"), "plan.pdf");
        assert_eq!(safe_file_name("...."), "file");
        assert_eq!(safe_file_name(".hidden"), "hidden");
        assert_eq!(safe_file_name("a\u{0}b\nc.txt"), "abc.txt");
        assert_eq!(
            safe_file_name(&"x".repeat(1000)).chars().count(),
            ATTACHMENT_NAME_MAX
        );
    }

    #[test]
    fn a_task_keeps_each_file_once_and_within_the_limit() {
        let ok = checked(&[file(1, "a/b.txt"), file(1, "again"), file(2, "c")]).unwrap();
        assert_eq!(ok.len(), 2);
        assert_eq!(ok[0].name, "b.txt");
        let many: Vec<_> = (1..=ATTACHMENTS_PER_TASK_MAX as i64 + 1)
            .map(|i| file(i, "f"))
            .collect();
        assert!(checked(&many).is_err());
        let mut bad = file(3, "x");
        bad.key = "short".into();
        assert!(checked(&[bad]).is_err());
        assert!(checked(&[file(0, "x")]).is_err());
        assert!(checked(&[file(-4, "x")]).is_err());
    }

    #[test]
    fn sizes_read_for_people() {
        assert_eq!(human_size(840), "840 B");
        assert_eq!(human_size(12_400), "12.4 KB");
        assert_eq!(human_size(3_100_000), "3.1 MB");
    }
}
