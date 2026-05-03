use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProofRecord {
    pub id: Uuid,
    pub original_filename: String,
    pub content_type: Option<String>,
    pub byte_size: usize,
    pub sha256: String,
    pub anchor_hash: String,
    pub captured_at: DateTime<Utc>,
    pub recorder_ip: String,
    pub recorder_user_agent: String,
    pub storage_uri: String,
    #[serde(skip_serializing, skip_deserializing, default)]
    pub file_bytes: Vec<u8>,
}

pub fn build_proof_record(
    original_filename: &str,
    content_type: Option<String>,
    file_bytes: Vec<u8>,
    recorder_ip: String,
    recorder_user_agent: String,
) -> ProofRecord {
    let id = Uuid::new_v4();
    let captured_at = Utc::now();
    let sha256 = sha256_hex(&file_bytes);
    let anchor_hash = sha256_hex(format!("{id}:{sha256}:{}", captured_at.to_rfc3339()).as_bytes());

    ProofRecord {
        id,
        original_filename: sanitize_filename(original_filename),
        content_type,
        byte_size: file_bytes.len(),
        sha256,
        anchor_hash,
        captured_at,
        recorder_ip,
        recorder_user_agent,
        storage_uri: format!("local://chronolens/proofs/{id}"),
        file_bytes,
    }
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    format!("{:x}", hasher.finalize())
}

pub fn sanitize_filename(name: &str) -> String {
    let sanitized: String = name
        .chars()
        .map(|ch| match ch {
            'a'..='z' | 'A'..='Z' | '0'..='9' | '.' | '-' | '_' => ch,
            _ => '_',
        })
        .collect();

    let trimmed = sanitized.trim_matches('_');
    if trimmed.is_empty() {
        "upload.bin".to_owned()
    } else {
        trimmed.to_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::{sanitize_filename, sha256_hex};

    #[test]
    fn hashes_are_stable() {
        assert_eq!(
            sha256_hex(b"chronolens"),
            "fc34713c9b6d111bcac503a198036186c6ccc1ddc266dad8b2b54b2f4f069fb1"
        );
    }

    #[test]
    fn filenames_are_sanitized() {
        assert_eq!(sanitize_filename("hello world!.jpg"), "hello_world_.jpg");
        assert_eq!(sanitize_filename("////"), "upload.bin");
    }
}
