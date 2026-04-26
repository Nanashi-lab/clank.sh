/// Exit codes for clank processes.
///
/// Maps bidirectionally to `brush_core::ExecutionExitCode`.
/// Phase 2 actively uses: Success(0), Error(1), BadArgs(2), NotExec(126), NotFound(127), Interrupted(130).
/// Others are defined for future phases.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum ExitCode {
    Success = 0,
    Error = 1,
    BadArgs = 2,
    Timeout = 3,
    RemoteFail = 4,
    AuthDenied = 5,
    BadJson = 6,
    GolemNA = 7,
    NotExec = 126,
    NotFound = 127,
    Interrupted = 130,
}

impl From<brush_core::ExecutionExitCode> for ExitCode {
    fn from(code: brush_core::ExecutionExitCode) -> Self {
        match u8::from(code) {
            0 => Self::Success,
            1 => Self::Error,
            2 => Self::BadArgs,
            126 => Self::NotExec,
            127 => Self::NotFound,
            130 => Self::Interrupted,
            _ => Self::Error,
        }
    }
}

impl From<ExitCode> for brush_core::ExecutionExitCode {
    fn from(code: ExitCode) -> Self {
        Self::from(code as u8)
    }
}

impl From<ExitCode> for u8 {
    fn from(code: ExitCode) -> Self {
        code as u8
    }
}
