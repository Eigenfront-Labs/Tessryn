//! A deterministic headless test harness (PRD §18.5, TEST-01, CORE-04, AGT-04).
//!
//! A [`Harness`] runs a [`Composer`] on a [`VirtualClock`] with a fixed viewport and the
//! default fixed-advance text measurer, so the same inputs always give the same frames.
//! Input goes through [`Composer::dispatch`], the same routing hosts use: a tap is
//! hit-tested at the centre of the target's bounds, so a covered or disabled control
//! fails the way it would for a user. Nodes are found with semantic [`Selector`]s, never
//! with coordinates written into the test.
//!
//! The harness reads nothing from the OS. Apps get storage and randomness through
//! [`tessryn_core::services`], and tests pass in [`MemoryStorage`] and [`SeededRng`].
//!
//! What headless tests can't show: native text input, screen-reader behaviour, real
//! fonts and GPU output or speed. Those need device tests (PRD §18.5).

#![warn(missing_docs)]

use std::fmt;
use std::time::Duration;

use tessryn_contracts::NodeInfo;
use tessryn_core::semantics::Action;
pub use tessryn_core::services::{MemoryStorage, SeededRng, Storage};
use tessryn_core::{
    ComposeCx, Composer, Dispatch, FrameReport, Input, NodeId, Point, Size, VirtualClock,
};
pub use tessryn_inspector::Selector;
use tessryn_inspector::{DEFAULT_CAPABILITIES, Inspector};
use tessryn_types::{DiagnosticDoc, DiagnosticLevel::Error};

/// The frame interval the harness advances by: 60 Hz.
pub const VSYNC: Duration = Duration::from_nanos(16_666_667);

/// Most frames [`Harness::settle`] runs before giving up.
pub const MAX_SETTLE_FRAMES: usize = 600;

/// Every code the harness reports.
pub const DIAGNOSTICS: &[DiagnosticDoc] = &[
    DiagnosticDoc {
        code: "test.not-settled",
        level: Error,
        summary: "The UI still wanted frames after 600 frames (10 virtual seconds), so it never became idle.",
        fix: "Look for an effect or animation that writes state on every frame.",
    },
    DiagnosticDoc {
        code: "test.not-found",
        level: Error,
        summary: "A selector found no node, more than one node, or a removed node.",
        fix: "Check the selector against a snapshot; give the node a unique test ID.",
    },
    DiagnosticDoc {
        code: "test.not-tappable",
        level: Error,
        summary: "The node has no on-screen area to tap, such as a node scrolled out of view or with zero size.",
        fix: "Scroll the node into view or send the action directly with act.",
    },
    DiagnosticDoc {
        code: "test.tap-intercepted",
        level: Error,
        summary: "A tap at the centre of the node reached a different node, so a user couldn't tap it either.",
        fix: "Check what covers the node, or whether another control is drawn on top.",
    },
    DiagnosticDoc {
        code: "test.input-rejected",
        level: Error,
        summary: "The input reached its target but nothing ran: the node is disabled, was removed, or has no handler for the action.",
        fix: "Enable the control, or add an on_action handler for the action.",
    },
    DiagnosticDoc {
        code: "test.assertion",
        level: Error,
        summary: "A harness assertion about the UI failed.",
        fix: "Compare the expected and actual values in the message with a snapshot.",
    },
];

/// Why a harness step failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TestError {
    /// One of the codes in [`DIAGNOSTICS`].
    pub code: &'static str,
    /// What happened.
    pub message: String,
}

impl TestError {
    fn new(code: &'static str, message: impl Into<String>) -> Self {
        debug_assert!(
            DIAGNOSTICS.iter().any(|d| d.code == code),
            "undocumented code {code}"
        );
        Self {
            code,
            message: message.into(),
        }
    }
}

impl fmt::Display for TestError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.code, self.message)
    }
}

impl std::error::Error for TestError {}

/// Fails with a `test.assertion` error unless `actual == expected`.
pub fn expect_eq<T: PartialEq + fmt::Debug>(
    what: &str,
    actual: T,
    expected: T,
) -> Result<(), TestError> {
    if actual == expected {
        Ok(())
    } else {
        Err(TestError::new(
            "test.assertion",
            format!("{what}: expected {expected:?}, got {actual:?}"),
        ))
    }
}

/// A UI under test.
pub struct Harness {
    ui: Composer,
    clock: VirtualClock,
    inspector: Inspector,
    inputs: Vec<String>,
    frames: Vec<FrameReport>,
}

impl fmt::Debug for Harness {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Harness")
            .field("now", &self.clock.now())
            .field("inputs", &self.inputs.len())
            .finish()
    }
}

impl Harness {
    /// Starts the UI at virtual time zero with the given viewport and runs frames until
    /// it is idle.
    pub fn new(
        viewport: Size,
        content: impl Fn(&mut ComposeCx<'_>) + 'static,
    ) -> Result<Self, TestError> {
        let mut ui = Composer::new(content);
        ui.set_viewport(viewport)
            .map_err(|e| TestError::new("test.assertion", format!("invalid viewport: {e:?}")))?;
        let mut h = Self {
            ui,
            clock: VirtualClock::new(),
            inspector: Inspector::new(
                "test",
                DEFAULT_CAPABILITIES,
                tessryn_inspector::MAX_PAGE_SIZE,
            )
            .expect("the default session is valid"),
            inputs: Vec::new(),
            frames: Vec::new(),
        };
        let first = h.ui.frame(h.clock.now());
        h.frames.push(first);
        h.settle()?;
        Ok(h)
    }

    /// The composer, for reads the harness doesn't wrap.
    pub fn ui(&self) -> &Composer {
        &self.ui
    }

    /// Every input sent so far, in order, as readable lines for test reports.
    pub fn inputs(&self) -> &[String] {
        &self.inputs
    }

    /// Advances the clock by one vsync and runs a frame.
    pub fn frame(&mut self) -> FrameReport {
        let now = self.clock.advance(VSYNC);
        let report = self.ui.frame(now);
        self.frames.push(report.clone());
        report
    }

    /// The report of every frame run so far, in order.
    pub fn frames(&self) -> &[FrameReport] {
        &self.frames
    }

    /// Runs one frame per vsync for `duration` of virtual time.
    pub fn advance(&mut self, duration: Duration) -> Vec<FrameReport> {
        let frames = duration.as_nanos().div_ceil(VSYNC.as_nanos());
        (0..frames).map(|_| self.frame()).collect()
    }

    /// Runs frames until the UI asks for no more. Returns how many ran.
    pub fn settle(&mut self) -> Result<usize, TestError> {
        for n in 0..MAX_SETTLE_FRAMES {
            if !self.ui.needs_frame() {
                return Ok(n);
            }
            self.frame();
        }
        Err(TestError::new(
            "test.not-settled",
            format!("still busy after {MAX_SETTLE_FRAMES} frames"),
        ))
    }

    /// The node a selector names in the last frame.
    pub fn find(&self, selector: &Selector) -> Result<NodeInfo, TestError> {
        self.inspector
            .find(&self.ui, selector)
            .map_err(|e| TestError::new("test.not-found", e.to_string()))
    }

    /// Whether a selector names exactly one node.
    pub fn exists(&self, selector: &Selector) -> bool {
        self.find(selector).is_ok()
    }

    fn node_id(info: &NodeInfo) -> NodeId {
        info.id
            .parse()
            .expect("the inspector writes valid node IDs")
    }

    fn deliver(
        &mut self,
        log: String,
        input: Input,
        target: NodeId,
    ) -> Result<Dispatch, TestError> {
        self.inputs.push(log);
        let outcome = self.ui.dispatch(input);
        match outcome {
            Dispatch::Handled { .. } => {
                self.settle()?;
                Ok(outcome)
            }
            Dispatch::NoTarget
            | Dispatch::StaleNode
            | Dispatch::Disabled { .. }
            | Dispatch::Unhandled { .. } => Err(TestError::new(
                "test.input-rejected",
                format!("input to {target} was not handled: {outcome:?}"),
            )),
        }
    }

    /// Taps the centre of the selected node through the same hit testing a user's tap
    /// goes through, then settles.
    pub fn tap(&mut self, selector: &Selector) -> Result<(), TestError> {
        let info = self.find(selector)?;
        let target = Self::node_id(&info);
        let b = info
            .bounds
            .filter(|b| b.width > 0.0 && b.height > 0.0)
            .ok_or_else(|| {
                TestError::new(
                    "test.not-tappable",
                    format!("{selector:?} has no visible area"),
                )
            })?;
        let point = Point::new(b.x + b.width / 2.0, b.y + b.height / 2.0);
        let hit = self.ui.hit_test(point);
        if hit != Some(target) {
            if self.ui.semantics(target).is_some_and(|s| s.disabled) {
                return Err(TestError::new(
                    "test.input-rejected",
                    format!("{selector:?} is disabled"),
                ));
            }
            return Err(TestError::new(
                "test.tap-intercepted",
                format!(
                    "a tap at ({}, {}) for {selector:?} reaches {hit:?} instead",
                    point.x, point.y
                ),
            ));
        }
        self.deliver(format!("tap {selector:?}"), Input::Tap(point), target)
            .map(drop)
    }

    /// Sends an action straight to the selected node, as a screen reader would, then
    /// settles.
    pub fn act(&mut self, selector: &Selector, action: Action) -> Result<(), TestError> {
        let target = Self::node_id(&self.find(selector)?);
        self.deliver(
            format!("{} {selector:?}", action.as_str()),
            Input::Action {
                node: target,
                action,
                text: None,
            },
            target,
        )
        .map(drop)
    }

    /// Replaces the selected field's text, as typing or dictation would, then settles.
    pub fn set_text(&mut self, selector: &Selector, text: &str) -> Result<(), TestError> {
        let target = Self::node_id(&self.find(selector)?);
        self.deliver(
            format!("set-text {selector:?} {text:?}"),
            Input::Action {
                node: target,
                action: Action::SetText,
                text: Some(text.to_owned()),
            },
            target,
        )
        .map(drop)
    }

    /// The selected node's current value, such as a text field's text. Tests see values
    /// that inspector sessions hide by default; a node marked sensitive still gives
    /// `None`.
    pub fn value(&self, selector: &Selector) -> Result<Option<String>, TestError> {
        let node = Self::node_id(&self.find(selector)?);
        Ok(self
            .ui
            .semantics(node)
            .filter(|s| !s.sensitive)
            .and_then(|s| s.value))
    }

    /// The checked state of every node with this role, in document order.
    pub fn checked(&self, role: &str) -> Vec<Option<bool>> {
        self.ui
            .semantic_tree()
            .nodes()
            .iter()
            .filter(|n| n.semantics.role.as_str() == role)
            .map(|n| n.semantics.checked)
            .collect()
    }

    /// The labels of every node with this role, in document order.
    pub fn labels(&self, role: &str) -> Vec<String> {
        self.ui
            .semantic_tree()
            .nodes()
            .iter()
            .filter(|n| n.semantics.role.as_str() == role)
            .map(|n| n.semantics.label.clone().unwrap_or_default())
            .collect()
    }

    /// The semantic tree as indented text, one node per line with its role, label,
    /// value, state, test ID and bounds. Two runs of the same inputs give the same text.
    pub fn semantics_text(&self) -> String {
        let tree = self.ui.semantic_tree();
        let nodes = tree.nodes();
        let mut out = String::new();
        let mut depth = vec![0usize; nodes.len()];
        for (i, n) in nodes.iter().enumerate() {
            for c in &n.children {
                depth[*c] = depth[i] + 1;
            }
            let s = &n.semantics;
            out.push_str(&"  ".repeat(depth[i]));
            out.push_str(s.role.as_str());
            if let Some(l) = &s.label {
                out.push_str(&format!(" {l:?}"));
            }
            if s.sensitive {
                out.push_str(" value=[redacted]");
            } else if let Some(v) = &s.value {
                out.push_str(&format!(" value={v:?}"));
            }
            if let Some(c) = s.checked {
                out.push_str(if c { " [x]" } else { " [ ]" });
            }
            if s.disabled {
                out.push_str(" disabled");
            }
            if let Some(t) = &s.test_id {
                out.push_str(&format!(" #{t}"));
            }
            let b = n.bounds;
            out.push_str(&format!(
                " @{},{} {}x{}\n",
                b.origin.x, b.origin.y, b.size.width, b.size.height
            ));
        }
        out
    }

    /// The last frame's scene as text, for snapshot comparisons.
    pub fn scene_text(&self) -> String {
        self.ui.scene().dump()
    }

    /// The last frame's report.
    pub fn report(&self) -> &FrameReport {
        self.ui.last_report()
    }
}
