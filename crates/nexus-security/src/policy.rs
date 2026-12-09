//! Classification takes structured, adapter-validated facts, not keywords.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Operation {
    WorkspaceRead,
    WorkspaceWrite,
    StartWorkspaceProcess,
    ExternalWrite,
    NetworkAccess,
    DestructiveChange,
    UnrestrictedGrant,
    Unverified,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Risk {
    Low,
    Medium,
    High,
    Critical,
    Unverified,
}

pub fn classify(operation: Operation) -> (Risk, &'static str) {
    match operation {
        Operation::WorkspaceRead => (Risk::Low, "Read-only access inside the workspace."),
        Operation::WorkspaceWrite => (Risk::Medium, "The request modifies a workspace file."),
        Operation::StartWorkspaceProcess => (
            Risk::Medium,
            "The request starts a workspace process. Sandbox rules still apply.",
        ),
        Operation::ExternalWrite => (Risk::High, "The target is outside the workspace."),
        Operation::NetworkAccess => (
            Risk::High,
            "The request allows communication outside the local machine.",
        ),
        Operation::DestructiveChange => (Risk::High, "The operation may irreversibly remove data."),
        Operation::UnrestrictedGrant => (
            Risk::Critical,
            "The requested scope exceeds the Strict policy boundary.",
        ),
        Operation::Unverified => (Risk::Unverified, "The request could not be verified."),
    }
}

impl Risk {
    pub fn label(self) -> &'static str {
        match self {
            Self::Low => "Low",
            Self::Medium => "Medium",
            Self::High => "High",
            Self::Critical => "Critical",
            Self::Unverified => "Not evaluated",
        }
    }
}
