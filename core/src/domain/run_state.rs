//! The run lifecycle as a state machine; every status change goes through one function.

#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize, specta::Type,
)]
#[serde(rename_all = "lowercase")]
pub enum RunStatus {
    Preparing,
    Running,
    Ready,
    Invalid,
    Posted,
    Abandoned,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RunEvent {
    /// Run files are written and the terminal is open.
    Launched,
    PrepareFailed,
    /// The agent signalled completion and its output passed validation.
    OutputValid,
    OutputInvalid,
    ReviewPosted,
    TimedOut,
    MarkedFailed,
    /// Left untouched for longer than the retention period.
    Expired,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("a run in state {from:?} cannot handle {event:?}")]
pub struct ForbiddenTransition {
    pub from: RunStatus,
    pub event: RunEvent,
}

impl RunStatus {
    /// At most one run in an active state may exist per pull request.
    pub fn is_active(self) -> bool {
        matches!(
            self,
            Self::Preparing | Self::Running | Self::Ready | Self::Invalid
        )
    }
}

pub fn transition(from: RunStatus, event: RunEvent) -> Result<RunStatus, ForbiddenTransition> {
    use RunEvent as E;
    use RunStatus as S;
    match (from, event) {
        (S::Preparing, E::Launched) => Ok(S::Running),
        (S::Preparing, E::PrepareFailed) => Ok(S::Abandoned),
        // A rewritten output file is read again, whatever the previous result was.
        (S::Running | S::Invalid | S::Ready, E::OutputValid) => Ok(S::Ready),
        (S::Running | S::Invalid | S::Ready, E::OutputInvalid) => Ok(S::Invalid),
        (S::Ready, E::ReviewPosted) => Ok(S::Posted),
        (S::Running, E::TimedOut) => Ok(S::Abandoned),
        (S::Preparing | S::Running | S::Ready | S::Invalid, E::MarkedFailed) => Ok(S::Abandoned),
        (S::Ready | S::Invalid, E::Expired) => Ok(S::Abandoned),
        _ => Err(ForbiddenTransition { from, event }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use RunEvent as E;
    use RunStatus as S;

    const STATES: [S; 6] = [
        S::Preparing,
        S::Running,
        S::Ready,
        S::Invalid,
        S::Posted,
        S::Abandoned,
    ];
    const EVENTS: [E; 8] = [
        E::Launched,
        E::PrepareFailed,
        E::OutputValid,
        E::OutputInvalid,
        E::ReviewPosted,
        E::TimedOut,
        E::MarkedFailed,
        E::Expired,
    ];

    fn allowed(from: S, event: E) -> Option<S> {
        let table = [
            (S::Preparing, E::Launched, S::Running),
            (S::Preparing, E::PrepareFailed, S::Abandoned),
            (S::Preparing, E::MarkedFailed, S::Abandoned),
            (S::Running, E::OutputValid, S::Ready),
            (S::Running, E::OutputInvalid, S::Invalid),
            (S::Running, E::TimedOut, S::Abandoned),
            (S::Running, E::MarkedFailed, S::Abandoned),
            (S::Invalid, E::OutputValid, S::Ready),
            (S::Invalid, E::OutputInvalid, S::Invalid),
            (S::Invalid, E::MarkedFailed, S::Abandoned),
            (S::Invalid, E::Expired, S::Abandoned),
            (S::Ready, E::OutputValid, S::Ready),
            (S::Ready, E::OutputInvalid, S::Invalid),
            (S::Ready, E::ReviewPosted, S::Posted),
            (S::Ready, E::MarkedFailed, S::Abandoned),
            (S::Ready, E::Expired, S::Abandoned),
        ];
        table
            .iter()
            .find(|(s, e, _)| (*s, *e) == (from, event))
            .map(|(_, _, to)| *to)
    }

    #[test]
    fn every_pair_is_either_allowed_or_an_error() {
        for from in STATES {
            for event in EVENTS {
                let expected = allowed(from, event).ok_or(ForbiddenTransition { from, event });
                assert_eq!(transition(from, event), expected, "{from:?} + {event:?}");
            }
        }
    }

    #[test]
    fn terminal_states_accept_nothing() {
        for from in [S::Posted, S::Abandoned] {
            assert!(!from.is_active());
            for event in EVENTS {
                assert!(transition(from, event).is_err(), "{from:?} + {event:?}");
            }
        }
    }
}
