use crate::domain::pr::Timestamp;

pub trait Clock: Send + Sync {
    fn now(&self) -> Timestamp;
}
