//! Automatic model routing and multi-model orchestration.

pub mod orchestrator;
pub mod router;

pub use orchestrator::{Analysis, CollaborationConfig, Orchestrator, Participant};
pub use router::{
    Candidate, ModelPerformance, PerformanceTracker, Router, RouterConfig, Selection, TaskKind,
    TaskProfile,
};
