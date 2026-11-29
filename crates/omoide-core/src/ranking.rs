use crate::models::ClipRow;

pub const HALF_LIFE_MS: i64 = 14 * 24 * 60 * 60 * 1000;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Weights {
    pub bm25: f64,
    pub substring: f64,
    pub frequency: f64,
    pub recency: f64,
    pub same_app: f64,
    pub pinned: f64,
    pub blocked: f64,
}

impl Default for Weights {
    fn default() -> Self {
        Self {
            bm25: 3.0,
            substring: 2.0,
            frequency: 2.0,
            recency: 1.5,
            same_app: 1.0,
            pinned: 4.0,
            blocked: -10.0,
        }
    }
}

pub fn recency_decay(created_at_ms: i64, now_ms: i64, half_life_ms: i64) -> f64 {
    let age = now_ms.saturating_sub(created_at_ms).max(0) as f64;
    0.5_f64.powf(age / half_life_ms.max(1) as f64)
}

pub fn score_hit(
    clip: &ClipRow,
    fts_rank: f64,
    substring: bool,
    foreground_app: &str,
    now_ms: i64,
    weights: Weights,
) -> f64 {
    let text_score = (-fts_rank).clamp(0.0, 10.0);
    let frequency = if clip.paste_count > 0 {
        (clip.paste_count as f64).ln_1p()
    } else {
        0.0
    };
    let same_app = if !foreground_app.is_empty() && clip.source_app == foreground_app {
        1.0
    } else {
        0.0
    };
    weights.bm25 * text_score
        + weights.substring * f64::from(substring)
        + weights.frequency * frequency
        + weights.recency * recency_decay(clip.created_at, now_ms, HALF_LIFE_MS)
        + weights.same_app * same_app
        + weights.pinned * f64::from(clip.pinned)
        + weights.blocked * f64::from(clip.blocked)
}
