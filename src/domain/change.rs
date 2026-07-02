/// The magnitude of a version change. Ordered: None < Patch < Minor < Major.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum BumpLevel {
    None,
    Patch,
    Minor,
    Major,
}

impl BumpLevel {
    /// Aggregate several bump levels into the strongest one. Empty yields `None`.
    pub fn aggregate(levels: impl IntoIterator<Item = BumpLevel>) -> BumpLevel {
        levels.into_iter().max().unwrap_or(BumpLevel::None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn aggregate_returns_the_highest_level() {
        let levels = [BumpLevel::Patch, BumpLevel::Major, BumpLevel::Minor];
        assert_eq!(BumpLevel::aggregate(levels), BumpLevel::Major);
    }

    #[test]
    fn aggregate_of_empty_is_none() {
        let levels: [BumpLevel; 0] = [];
        assert_eq!(BumpLevel::aggregate(levels), BumpLevel::None);
    }

    #[test]
    fn ordering_is_none_patch_minor_major() {
        assert!(BumpLevel::None < BumpLevel::Patch);
        assert!(BumpLevel::Patch < BumpLevel::Minor);
        assert!(BumpLevel::Minor < BumpLevel::Major);
    }
}
