use crate::domain::pr::RunId;

/// Source of fresh run ids; the core itself has no randomness.
pub trait RunIds: Send + Sync {
    fn next(&self) -> RunId;
}
