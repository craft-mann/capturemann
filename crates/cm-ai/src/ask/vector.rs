//! Vector helpers for the index (ASK-1, ASK-2): cosine, nearest chunks and reciprocal rank
//! fusion. Pure.

/// Length of the vector.
pub fn norm(v: &[f32]) -> f32 {
    v.iter().map(|x| x * x).sum::<f32>().sqrt()
}

/// `v` scaled to length 1 (a zero vector stays zero).
pub fn normalized(v: &[f32]) -> Vec<f32> {
    let n = norm(v);
    if n <= f32::EPSILON {
        return v.to_vec();
    }
    v.iter().map(|x| x / n).collect()
}

/// Cosine similarity; 0 when either vector is zero or the lengths differ.
pub fn cosine(a: &[f32], b: &[f32]) -> f32 {
    if a.len() != b.len() || a.is_empty() {
        return 0.0;
    }
    let dot: f32 = a.iter().zip(b).map(|(x, y)| x * y).sum();
    let d = norm(a) * norm(b);
    if d <= f32::EPSILON {
        0.0
    } else {
        dot / d
    }
}

/// The `k` best `(position, score)` of `candidates` against `query`, best first.
pub fn nearest(query: &[f32], candidates: &[&[f32]], k: usize) -> Vec<(usize, f32)> {
    let mut s: Vec<(usize, f32)> = candidates
        .iter()
        .enumerate()
        .map(|(i, c)| (i, cosine(query, c)))
        .collect();
    s.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
    s.truncate(k);
    s
}

/// Reciprocal rank fusion of ranked lists of ids (best first): score is the sum of
/// `1 / (60 + rank)`; ties keep the order of first appearance.
pub fn rrf<T: Clone + PartialEq>(lists: &[Vec<T>]) -> Vec<(T, f32)> {
    let mut out: Vec<(T, f32)> = Vec::new();
    for list in lists {
        for (rank, id) in list.iter().enumerate() {
            let add = 1.0 / (60.0 + rank as f32 + 1.0);
            match out.iter_mut().find(|(x, _)| x == id) {
                Some(e) => e.1 += add,
                None => out.push((id.clone(), add)),
            }
        }
    }
    out.sort_by(|a, b| b.1.total_cmp(&a.1));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cosine_basics() {
        assert!((cosine(&[1.0, 0.0], &[2.0, 0.0]) - 1.0).abs() < 1e-6);
        assert!(cosine(&[1.0, 0.0], &[0.0, 1.0]).abs() < 1e-6);
        assert_eq!(cosine(&[0.0, 0.0], &[1.0, 0.0]), 0.0);
        assert_eq!(cosine(&[1.0], &[1.0, 2.0]), 0.0);
    }

    #[test]
    fn nearest_orders_and_truncates() {
        let a = [1.0f32, 0.0];
        let b = [0.9f32, 0.1];
        let c = [0.0f32, 1.0];
        let r = nearest(&[1.0, 0.0], &[&c, &b, &a], 2);
        assert_eq!(r.iter().map(|x| x.0).collect::<Vec<_>>(), vec![2, 1]);
    }

    #[test]
    fn rrf_prefers_ids_in_both_lists() {
        let r = rrf(&[vec!["a", "b", "c"], vec!["b", "d", "e"]]);
        assert_eq!(r[0].0, "b");
        assert_eq!(r.len(), 5);
    }

    #[test]
    fn normalized_has_length_one() {
        assert!((norm(&normalized(&[3.0, 4.0])) - 1.0).abs() < 1e-6);
    }
}
