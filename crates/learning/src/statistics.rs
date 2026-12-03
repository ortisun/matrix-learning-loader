//! How the statistics page classifies results. The page and its CSV export
//! both use these rules.

/// Accuracy (in basis points) at which a domain counts as ready.
pub const READY_BPS: u32 = 8_000;
/// Below this accuracy a domain is a priority.
pub const PRIORITY_BELOW_BPS: u32 = 6_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DomainStatus {
    Ready,
    InProgress,
    Priority,
    NoData,
}

pub fn domain_status(tasks: u64, accuracy_bps: Option<u32>) -> DomainStatus {
    match accuracy_bps {
        _ if tasks == 0 => DomainStatus::NoData,
        None => DomainStatus::NoData,
        Some(bps) if bps >= READY_BPS => DomainStatus::Ready,
        Some(bps) if bps >= PRIORITY_BELOW_BPS => DomainStatus::InProgress,
        Some(_) => DomainStatus::Priority,
    }
}

/// Share of reviews recalled (not rated Again), in basis points.
pub fn retention_bps(reviews: u64, again: u64) -> Option<u32> {
    (reviews > 0 && again <= reviews).then(|| (10_000 * (reviews - again) / reviews) as u32)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn domains_need_tasks_before_a_status() {
        assert_eq!(domain_status(0, Some(9_000)), DomainStatus::NoData);
        assert_eq!(domain_status(3, None), DomainStatus::NoData);
        assert_eq!(domain_status(3, Some(8_000)), DomainStatus::Ready);
        assert_eq!(domain_status(3, Some(7_999)), DomainStatus::InProgress);
        assert_eq!(domain_status(3, Some(6_000)), DomainStatus::InProgress);
        assert_eq!(domain_status(3, Some(5_999)), DomainStatus::Priority);
    }

    #[test]
    fn retention_is_the_share_not_forgotten() {
        assert_eq!(retention_bps(0, 0), None);
        assert_eq!(retention_bps(10, 1), Some(9_000));
        assert_eq!(retention_bps(3, 4), None);
    }
}
