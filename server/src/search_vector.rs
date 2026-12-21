//! Reusable zero-dependency hybrid text + 128-dim cosine vector search utilities.
//! Shared across Addon Catalog/Mirror, Codex, Guides, Packs, and UI/Macro Strings.

pub const EMBED_DIM: usize = 128;

#[inline]
pub fn fnv1a_32(bytes: &[u8]) -> u32 {
    let mut h: u32 = 0x811c_9dc5;
    for &b in bytes {
        h ^= b as u32;
        h = h.wrapping_mul(0x0100_0193);
    }
    h
}

/// Fast deterministic 128-dim L2-normalized dense vector using word tokens + char trigrams.
/// Provides typo tolerance and partial-stem cosine similarity with zero external ML deps.
pub fn compute_text_embedding(text: &str) -> Vec<f32> {
    let mut vec = vec![0.0f32; EMBED_DIM];
    let lower = text.to_ascii_lowercase();
    for tok in lower.split(|c: char| !c.is_ascii_alphanumeric()) {
        if tok.len() < 2 {
            continue;
        }
        let th = fnv1a_32(tok.as_bytes());
        vec[(th as usize) % EMBED_DIM] += 2.0;

        let bytes = tok.as_bytes();
        if bytes.len() >= 3 {
            for win in bytes.windows(3) {
                let gh = fnv1a_32(win);
                let sign = if (gh & 1) == 0 { 1.0 } else { -1.0 };
                vec[((gh >> 1) as usize) % EMBED_DIM] += sign * 0.7;
            }
        }
    }
    let norm: f32 = vec.iter().map(|x| x * x).sum::<f32>().sqrt();
    if norm > 0.0 {
        for x in &mut vec {
            *x /= norm;
        }
    }
    vec
}

pub fn cosine_similarity(a: &[f32], b: &[f32]) -> f32 {
    if a.len() != b.len() || a.is_empty() {
        return 0.0;
    }
    a.iter().zip(b.iter()).map(|(x, y)| x * y).sum()
}

/// Scores a document text against a precomputed query vector + raw query string.
/// Combines exact substring boost with char-trigram/token cosine similarity.
pub fn score_hybrid_text(query_lower: &str, query_vec: &[f32], doc_text: &str) -> f32 {
    if query_lower.is_empty() {
        return 0.0;
    }
    let doc_lower = doc_text.to_ascii_lowercase();
    let exact = if doc_lower.contains(query_lower) {
        0.45
    } else {
        0.0
    };
    let token_hits = query_lower
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|t| t.len() >= 2 && doc_lower.contains(t))
        .count() as f32;
    let tok_boost = (token_hits * 0.12).min(0.36);
    let doc_vec = compute_text_embedding(&doc_lower);
    let sim = cosine_similarity(query_vec, &doc_vec).max(0.0);
    sim + exact + tok_boost
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hybrid_text_scores_typo_and_semantic_matches() {
        let qv = compute_text_embedding("fire resist cloak");
        let good = score_hybrid_text(
            "fire resist cloak",
            &qv,
            "Onyxia Scale Cloak +16 Fire Resistance back epic",
        );
        let unrelated = score_hybrid_text(
            "fire resist cloak",
            &qv,
            "Linen Cloth crafting reagent vendor",
        );
        assert!(good > unrelated);
        assert!(good > 0.25);
    }
}
