//! Read one immutable snapshot. Cancellation always discards the partial result.
pub fn bounded_sum(values: &[u64], mut cancelled: impl FnMut() -> bool) -> Option<u128> {
    let mut total = 0_u128;
    for chunk in values.chunks(256) {
        if cancelled() {
            return None;
        }
        let subtotal = chunk
            .iter()
            .try_fold(0_u64, |sum, &value| sum.checked_add(value))
            .map(u128::from)
            .unwrap_or_else(|| chunk.iter().copied().map(u128::from).sum());
        total += subtotal;
    }
    (!cancelled()).then_some(total)
}

#[test]
fn equivalence_and_cancellation() {
    for values in [vec![], vec![0, 1, 1], vec![u64::MAX, 1], vec![42; 65537]] {
        let reference = values.iter().copied().map(u128::from).sum();
        assert_eq!(bounded_sum(&values, || false), Some(reference));
        assert_eq!(bounded_sum(&values, || true), None);
    }
    let mut checks = 0;
    let values = [1; 513];
    let sum = bounded_sum(&values, || {
        checks += 1;
        checks == 2
    });
    assert_eq!((sum, checks), (None, 2));
    assert_eq!(bounded_sum(&values, || false), Some(513));
}
