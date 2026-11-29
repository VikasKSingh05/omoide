use image::RgbaImage;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

#[derive(Clone, Debug, Default)]
pub struct CapturedClip {
    pub kind: String,
    pub text: String,
    pub html: Option<String>,
    pub image: Option<RgbaImage>,
}

impl CapturedClip {
    pub fn text(kind: &str, text: impl Into<String>) -> Self {
        Self {
            kind: kind.to_owned(),
            text: text.into(),
            ..Self::default()
        }
    }

    pub fn content_hash(&self) -> String {
        let mut hasher = Sha256::new();
        hasher.update(self.text.as_bytes());
        if let Some(html) = self.html.as_deref().filter(|value| !value.is_empty()) {
            hasher.update(b"\0html\0");
            hasher.update(html.as_bytes());
        }
        if let Some(image) = &self.image {
            // v1 hashed Pillow's RGB pixel bytes for DIB captures; keep that identity stable.
            hasher.update(b"\0image\0");
            let rgb: Vec<u8> = image
                .pixels()
                .flat_map(|pixel| [pixel.0[0], pixel.0[1], pixel.0[2]])
                .collect();
            hasher.update(&rgb);
        }
        format!("{:x}", hasher.finalize())
    }

    pub fn is_empty(&self) -> bool {
        self.text.trim().is_empty()
            && self
                .html
                .as_deref()
                .is_none_or(|value| value.trim().is_empty())
            && self.image.is_none()
    }
}

pub fn round_score(value: f64) -> f64 {
    if value.is_finite() {
        (value * 10_000.0).round() / 10_000.0
    } else {
        value
    }
}

fn serialize_rounded_score<S>(value: &f64, serializer: S) -> Result<S::Ok, S::Error>
where
    S: serde::Serializer,
{
    serializer.serialize_f64(round_score(*value))
}

fn serialize_optional_string<S>(value: &Option<String>, serializer: S) -> Result<S::Ok, S::Error>
where
    S: serde::Serializer,
{
    serializer.serialize_str(value.as_deref().unwrap_or(""))
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct ClipRow {
    pub id: i64,
    pub created_at: i64,
    pub kind: String,
    pub text: String,
    #[serde(skip_serializing, default)]
    pub html: Option<String>,
    pub blob_hash: Option<String>,
    pub source_app: String,
    #[serde(serialize_with = "serialize_optional_string")]
    pub source_title: Option<String>,
    pub char_len: i64,
    pub paste_count: i64,
    pub last_pasted_at: Option<i64>,
    pub pinned: bool,
    pub blocked: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SearchHit {
    #[serde(flatten)]
    pub clip: ClipRow,
    #[serde(serialize_with = "serialize_rounded_score")]
    pub score: f64,
    pub terms: Vec<String>,
    pub snippet: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct Stats {
    pub total: i64,
    pub text: i64,
    pub image: i64,
    pub blocked: i64,
    pub oldest_day: Option<String>,
}
