//! Opens the agent once outside a review, to check the setup.

use super::runs::StateError;
use super::{settings, Deps};
use crate::domain::pr::RunId;
use crate::domain::run::{self, TRIAL_RUN};

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum TrialLaunchError {
    #[error(transparent)]
    State(#[from] StateError),
    #[error("no agent is configured")]
    NoAgent,
    #[error("the terminal could not be opened: {0}")]
    Failed(String),
}

pub fn trial_launch(deps: &Deps) -> Result<(), TrialLaunchError> {
    let settings = settings::load(deps)?;
    let agent = settings.agents.first().ok_or(TrialLaunchError::NoAgent)?;
    // Creates the session folder and the folder the launch script goes into.
    deps.run_files
        .write(&RunId::new(TRIAL_RUN), &[])
        .map_err(|error| TrialLaunchError::Failed(error.to_string()))?;
    deps.terminal
        .open(&run::trial_launch(agent, &deps.layout))
        .map_err(|error| TrialLaunchError::Failed(error.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fakes::harness;

    #[test]
    fn opens_the_agent_in_the_session_folder() {
        let h = harness();
        trial_launch(&h.deps).expect("launched");
        let launches = h.terminal.launches.lock().expect("lock");
        assert_eq!(launches.len(), 1);
        assert_eq!(
            launches[0].cwd,
            std::path::PathBuf::from("/data/.pr-zero/workspace")
        );
        assert!(!launches[0].args.iter().any(|arg| arg == "--settings"));

        drop(launches);
        h.terminal.fail_at.set("open");
        assert!(matches!(
            trial_launch(&h.deps),
            Err(TrialLaunchError::Failed(_))
        ));
    }
}
