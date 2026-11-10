use pr_zero_core::domain::pr::RunId;
use pr_zero_core::ports::run_ids::RunIds;

const LENGTH: usize = 8;
const ALPHABET: &[u8] = b"abcdefghijklmnopqrstuvwxyz0123456789";

/// Short random ids: they appear in paths, so they stay lowercase and plain.
pub struct RandomRunIds;

impl RunIds for RandomRunIds {
    fn next(&self) -> RunId {
        let id: String = (0..LENGTH)
            .map(|_| char::from(ALPHABET[rand::random_range(0..ALPHABET.len())]))
            .collect();
        RunId::new(id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_are_short_plain_and_differ() {
        let (first, second) = (RandomRunIds.next(), RandomRunIds.next());
        assert_eq!(first.as_str().len(), LENGTH);
        assert!(first.as_str().bytes().all(|byte| ALPHABET.contains(&byte)));
        assert_ne!(first, second);
    }
}
