//! Randomized equivalence: incremental updates must match recomputing everything.
//!
//! Each seed builds a random graph of signals and memos, including memos whose
//! dependencies change with a condition, and effects that watch memos. Then it applies
//! random writes, alone or in batches, and after every transaction checks that:
//!
//! - every memo equals the value computed from scratch by a plain-Rust oracle;
//! - every effect has seen its memo's current value, and ran exactly once if the value
//!   changed in that transaction and not at all otherwise;
//! - every memo depends on exactly the nodes its formula read last time, and every node
//!   lists exactly those readers, so a branch no longer taken stops being a dependency
//!   in both directions;
//! - a fresh runtime built from the final signal values agrees with the incremental one.
//!
//! Seeds are fixed, so a failure names a seed that reproduces it.

use std::cell::RefCell;
use std::rc::Rc;

use tessryn_reactivity::{Memo, Runtime, ScopeId, Signal};

/// Small deterministic generator (SplitMix64), so the test needs no dependencies.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }

    fn value(&mut self) -> i64 {
        self.below(7) as i64 - 3
    }
}

/// A memo's formula over earlier nodes (indices into the combined node list).
#[derive(Debug, Clone, Copy)]
enum Op {
    Add(usize, usize),
    Mul(usize, usize),
    Sign(usize),
    /// `if cond > 0 { a } else { b }`: reads only one branch, so dependencies change.
    Select {
        cond: usize,
        a: usize,
        b: usize,
    },
}

impl Op {
    fn eval(self, get: impl Fn(usize) -> i64) -> i64 {
        match self {
            Op::Add(a, b) => (get(a) + get(b)).clamp(-1000, 1000),
            Op::Mul(a, b) => (get(a) * get(b)).clamp(-1000, 1000),
            Op::Sign(a) => get(a).signum(),
            Op::Select { cond, a, b } => {
                if get(cond) > 0 {
                    get(a)
                } else {
                    get(b)
                }
            }
        }
    }
}

impl Op {
    /// The distinct nodes this formula reads, given current values.
    fn reads(self, get: impl Fn(usize) -> i64) -> Vec<usize> {
        let mut read = match self {
            Op::Add(a, b) | Op::Mul(a, b) => vec![a, b],
            Op::Sign(a) => vec![a],
            Op::Select { cond, a, b } => vec![cond, if get(cond) > 0 { a } else { b }],
        };
        read.sort_unstable();
        read.dedup();
        read
    }
}

#[derive(Clone, Copy)]
enum Node {
    Signal(Signal<i64>),
    Memo(Memo<i64>),
}

fn read(rt: &Runtime, node: Node) -> i64 {
    match node {
        Node::Signal(s) => rt.get(s),
        Node::Memo(m) => rt.get(m),
    }
}

/// Builds the graph in `rt`. Signals come first in the node list, then memos.
fn build(rt: &Runtime, scope: ScopeId, values: &[i64], ops: &[Op]) -> Vec<Node> {
    let mut nodes: Vec<Node> = values
        .iter()
        .map(|v| Node::Signal(rt.signal(scope, *v).unwrap()))
        .collect();
    for op in ops {
        let inputs = nodes.clone();
        let op = *op;
        let memo = rt
            .memo(scope, move |rt| op.eval(|i| read(rt, inputs[i])))
            .unwrap();
        nodes.push(Node::Memo(memo));
    }
    nodes
}

/// The oracle: every node's value computed from scratch, in order.
fn oracle(values: &[i64], ops: &[Op]) -> Vec<i64> {
    let mut all = values.to_vec();
    for op in ops {
        let v = op.eval(|i| all[i]);
        all.push(v);
    }
    all
}

fn random_op(rng: &mut Rng, available: usize) -> Op {
    let mut pick = || rng.below(available);
    match pick() % 4 {
        0 => Op::Add(pick(), pick()),
        1 => Op::Mul(pick(), pick()),
        2 => Op::Sign(pick()),
        _ => Op::Select {
            cond: pick(),
            a: pick(),
            b: pick(),
        },
    }
}

/// What each effect has seen: its latest value and how many times it ran.
type Seen = Rc<RefCell<Vec<(i64, u32)>>>;

fn run_seed(seed: u64) {
    let mut rng = Rng(seed);
    let signal_count = 2 + rng.below(6);
    let memo_count = 3 + rng.below(18);
    let mut values: Vec<i64> = (0..signal_count).map(|_| rng.value()).collect();
    let ops: Vec<Op> = (0..memo_count)
        .map(|i| random_op(&mut rng, signal_count + i))
        .collect();

    let rt = Runtime::new();
    let root = rt.root_scope();
    let nodes = build(&rt, root, &values, &ops);

    // Effects on a random subset of memos.
    let watched: Vec<usize> = (signal_count..nodes.len())
        .filter(|_| rng.below(3) == 0)
        .collect();
    let seen: Seen = Rc::new(RefCell::new(vec![(0, 0); watched.len()]));
    for (slot, &index) in watched.iter().enumerate() {
        let Node::Memo(memo) = nodes[index] else {
            unreachable!()
        };
        let seen = seen.clone();
        rt.effect(root, move |rt, _| {
            let v = rt.get(memo);
            let mut seen = seen.borrow_mut();
            seen[slot] = (v, seen[slot].1 + 1);
        })
        .unwrap();
    }

    let mut expected = oracle(&values, &ops);
    for step in 0..60 {
        let writes = if rng.below(3) == 0 {
            1 + rng.below(4)
        } else {
            1
        };
        let changes: Vec<(usize, i64)> = (0..writes)
            .map(|_| (rng.below(signal_count), rng.value()))
            .collect();
        let runs_before: Vec<u32> = seen.borrow().iter().map(|s| s.1).collect();

        let apply = |rt: &Runtime| {
            for (i, v) in &changes {
                let Node::Signal(s) = nodes[*i] else {
                    unreachable!()
                };
                rt.set(s, *v).unwrap();
            }
        };
        if writes > 1 {
            rt.batch(apply).unwrap()
        } else {
            apply(&rt)
        }
        for (i, v) in &changes {
            values[*i] = *v;
        }

        let previous = std::mem::replace(&mut expected, oracle(&values, &ops));
        for (i, node) in nodes.iter().enumerate() {
            assert_eq!(
                read(&rt, *node),
                expected[i],
                "seed {seed} step {step}: node {i} ({:?})",
                ops.get(i.wrapping_sub(signal_count))
            );
        }
        let mut readers = vec![0; nodes.len()];
        for &index in &watched {
            readers[index] += 1;
        }
        for (m, op) in ops.iter().enumerate() {
            let Node::Memo(memo) = nodes[signal_count + m] else {
                unreachable!()
            };
            let reads = op.reads(|i| expected[i]);
            assert_eq!(
                rt.source_count(memo),
                Ok(reads.len()),
                "seed {seed} step {step}: memo {m} has the wrong dependencies"
            );
            for i in reads {
                readers[i] += 1;
            }
        }
        for (i, node) in nodes.iter().enumerate() {
            let count = match node {
                Node::Signal(s) => rt.observer_count(*s),
                Node::Memo(m) => rt.observer_count(*m),
            };
            assert_eq!(
                count,
                Ok(readers[i]),
                "seed {seed} step {step}: node {i} has the wrong readers"
            );
        }
        for (slot, &index) in watched.iter().enumerate() {
            let (value, runs) = seen.borrow()[slot];
            assert_eq!(
                value, expected[index],
                "seed {seed} step {step}: effect on node {index} saw a stale value"
            );
            let changed = previous[index] != expected[index];
            assert_eq!(
                runs - runs_before[slot],
                u32::from(changed),
                "seed {seed} step {step}: effect on node {index} should run once per change and never otherwise"
            );
        }
    }

    // A full rebuild from the final values agrees with the incremental result.
    let fresh = Runtime::new();
    let fresh_root = fresh.root_scope();
    let rebuilt = build(&fresh, fresh_root, &values, &ops);
    for (i, (a, b)) in nodes.iter().zip(&rebuilt).enumerate() {
        assert_eq!(
            read(&rt, *a),
            read(&fresh, *b),
            "seed {seed}: node {i} differs from a full rebuild"
        );
    }
    assert!(
        rt.take_errors().is_empty(),
        "seed {seed}: unexpected errors"
    );
}

#[test]
fn incremental_updates_match_full_recomputation() {
    for seed in 0..300 {
        run_seed(seed);
    }
}

#[test]
fn unchanged_inputs_cause_no_work() {
    let mut rng = Rng(7);
    let values: Vec<i64> = (0..4).map(|_| rng.value()).collect();
    let ops: Vec<Op> = (0..12).map(|i| random_op(&mut rng, 4 + i)).collect();
    let rt = Runtime::new();
    let root = rt.root_scope();
    let nodes = build(&rt, root, &values, &ops);
    for node in &nodes {
        read(&rt, *node);
    }
    let before = rt.stats();
    for (i, v) in values.iter().enumerate() {
        let Node::Signal(s) = nodes[i] else {
            unreachable!()
        };
        assert_eq!(rt.set(s, *v), Ok(false));
    }
    for node in &nodes {
        read(&rt, *node);
    }
    assert_eq!(
        rt.stats(),
        before,
        "rewriting equal values recomputed nothing"
    );
}
