use std::fmt;

/// Why a reactive operation failed. Each variant has a stable [`code`](Self::code).
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum ReactiveError {
    /// The handle's scope was disposed, so the value no longer exists.
    StaleHandle {
        /// What the handle pointed at: `signal`, `memo`, `effect` or `scope`.
        kind: &'static str,
    },
    /// A memo read itself while computing, directly or through other memos.
    Cycle,
    /// A signal was written while a memo was computing. Memos must be pure.
    WriteDuringDerivation,
    /// Effects kept writing signals that re-triggered effects, and the transaction was
    /// stopped after this many passes.
    EffectLoop {
        /// The passes run before stopping.
        passes: u32,
    },
}

impl ReactiveError {
    /// The stable code for this error.
    pub fn code(&self) -> &'static str {
        match self {
            Self::StaleHandle { .. } => "reactive.stale-handle",
            Self::Cycle => "reactive.cycle",
            Self::WriteDuringDerivation => "reactive.write-in-derived",
            Self::EffectLoop { .. } => "reactive.effect-loop",
        }
    }
}

impl fmt::Display for ReactiveError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::StaleHandle { kind } => {
                write!(f, "this {kind} handle is stale: its scope was disposed")
            }
            Self::Cycle => f.write_str("a memo depends on its own value"),
            Self::WriteDuringDerivation => {
                f.write_str("signals can't be written while a memo computes; memos must be pure")
            }
            Self::EffectLoop { passes } => {
                write!(
                    f,
                    "effects kept re-triggering each other; stopped after {passes} passes"
                )
            }
        }
    }
}

impl std::error::Error for ReactiveError {}
