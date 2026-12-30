//! Short labels. Pass complete grapheme clusters from the selected text engine.
//! The callback shapes the whole candidate, applies local fallback, checks advance
//! and ink bounds, and returns a reusable layout only when it fits.
pub fn fit_text<L>(clusters: &[&str], mut layout: impl FnMut(&str) -> Option<L>) -> Option<L> {
    let mut label = clusters.concat();
    if let Some(full) = layout(&label) {
        return Some(full);
    }
    for cluster in clusters.iter().rev() {
        label.truncate(label.len() - cluster.len());
        label.push('…');
        if let Some(fit) = layout(&label) {
            return Some(fit);
        }
        label.pop();
    }
    None
}

#[test]
fn reshapes_whole_candidates_and_never_splits_clusters() {
    let parts = ["A\u{301}", "中", "🧑‍💻", "7", "5", "%"];
    let mut seen = Vec::new();
    let result = fit_text(&parts, |s| {
        seen.push(s.to_owned());
        (s == "A\u{301}中🧑‍💻…").then(|| s.to_owned())
    });
    assert_eq!(result.as_deref(), Some("A\u{301}中🧑‍💻…"));
    assert_eq!(
        seen,
        [
            "A\u{301}中🧑‍💻75%",
            "A\u{301}中🧑‍💻75…",
            "A\u{301}中🧑‍💻7…",
            "A\u{301}中🧑‍💻…"
        ]
    );
    assert_eq!(fit_text(&parts, |s| (s == "…").then_some(1)), Some(1));
    assert_eq!(fit_text(&parts, |_| None::<()>), None);
}
