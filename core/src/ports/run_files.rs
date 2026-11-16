use crate::domain::pr::RunId;
use crate::domain::run_folder::RunFile;

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("run folder: {0}")]
pub struct RunFilesError(pub String);

/// What the agent has written so far.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgentOutput {
    pub review: Option<String>,
    /// Content of the completion marker; present once the agent says it is finished.
    pub done: Option<String>,
    /// The earlier comments the run was given, for a re-review.
    pub previous: Option<String>,
    /// The agent's progress file while it works; untrusted.
    pub progress: Option<String>,
}

pub trait RunFiles: Send + Sync {
    /// Creates the run folder (and the shared session folder) and writes the files into it.
    fn write(&self, run: &RunId, files: &[RunFile]) -> Result<(), RunFilesError>;
    fn read_output(&self, run: &RunId) -> Result<AgentOutput, RunFilesError>;
    /// Leaves the marker that makes the launch script end the session; a missing folder is fine.
    fn ask_to_close(&self, run: &RunId) -> Result<(), RunFilesError>;
    fn remove(&self, run: &RunId) -> Result<(), RunFilesError>;
}
