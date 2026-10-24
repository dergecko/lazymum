//! Predictable ids for tests.

use std::sync::atomic::{AtomicU64, Ordering};

use uuid::Uuid;

use crate::ports::id_generator::IdGenerator;

/// An [`IdGenerator`] returning the UUIDs 1, 2, 3 and so on.
#[derive(Debug, Default)]
pub struct SequentialIdGenerator {
    last_issued: AtomicU64,
}

impl IdGenerator for SequentialIdGenerator {
    fn new_uuid(&self) -> Uuid {
        let number = self.last_issued.fetch_add(1, Ordering::Relaxed) + 1;
        Uuid::from_u128(u128::from(number))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn should_issue_ids_in_sequence_starting_at_one() {
        let generator = SequentialIdGenerator::default();

        let ids = [
            generator.new_uuid(),
            generator.new_uuid(),
            generator.new_uuid(),
        ];

        assert_eq!(
            ids,
            [Uuid::from_u128(1), Uuid::from_u128(2), Uuid::from_u128(3)]
        );
    }
}
