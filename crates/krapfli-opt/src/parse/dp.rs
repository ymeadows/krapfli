//! The forward dynamic program over the positions of a meta-block.

use super::DictMatcher;
use super::assemble::Planned;
use super::cand::Evaluator;
use super::codes::insert_code;
use super::graph::{
    Graph, KIND_DICT, KIND_EXPLICIT, KIND_IMPLICIT, Label, NONE, Start, StartQueue,
};
use super::layout::{Layout, window_max};
use super::model::CostModel;
use crate::types::Error;
use krapfli::MetaBlockEnv;
use krapfli::ir::{Command, DistSymbol};
use krapfli_lz::MatchTable;

/// Search limits of one parse.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct DpParams {
    /// Candidate command starts kept in the queue.
    pub(super) starts: usize,
    /// Labels (distinct distance caches) per position.
    pub(super) labels: usize,
    /// Copies are evaluated at every length up to this, beyond only at full length.
    pub(super) length_cap: u32,
    /// After a copy longer than this, the covered positions start no copies.
    pub(super) skip_len: u32,
}

/// Everything one parse reads.
pub(super) struct DpInput<'a> {
    pub(super) env: MetaBlockEnv<'a>,
    pub(super) lay: &'a Layout,
    pub(super) model: &'a CostModel,
    pub(super) table: &'a MatchTable,
    pub(super) dict: Option<&'a dyn DictMatcher>,
    /// Dictionary references of the seed parse: (position, length, word length, offset).
    pub(super) seed_dict: &'a [(usize, u32, u32, u32)],
    pub(super) start_cache: [u32; 4],
    pub(super) params: DpParams,
}

/// Runs the parse; returns the commands with their positions.
pub(super) fn run(inp: &DpInput<'_>) -> Result<Vec<Planned>, Error> {
    let n = inp.lay.n;
    let window = window_max(inp.env.window_bits)?;
    let end = inp.env.start.saturating_add(n);
    let data = inp
        .env
        .data
        .get(..end)
        .ok_or(Error::InvariantViolated("meta-block outside the data"))?;
    let mut g = Graph::new(n, inp.params.labels, inp.start_cache)?;
    let mut queue = StartQueue::new(inp.params.starts);
    let mut ev = Evaluator::new(inp, data, window);
    let mut starts: Vec<Start> = Vec::new();
    let mut fresh: Vec<Start> = Vec::new();
    let mut skip_until = 0usize;
    for s in 0..n {
        node_starts(&g, inp, s, &mut fresh);
        starts.clear();
        starts.extend_from_slice(queue.entries());
        starts.extend_from_slice(&fresh);
        for st in &fresh {
            queue.push(*st);
        }
        if s < skip_until || starts.is_empty() {
            continue;
        }
        let reach = ev.eval(&mut g, s, &starts);
        if reach > inp.params.skip_len {
            skip_until = s.saturating_add(usize::try_from(reach).unwrap_or(usize::MAX));
        }
    }
    backtrack(&g, inp)
}

/// The reachable labels of position `s` as command starts.
fn node_starts(g: &Graph, inp: &DpInput<'_>, s: usize, out: &mut Vec<Start>) {
    out.clear();
    let prefix = inp.model.literals(0, s);
    let cmd_type = inp.lay.cmd_type.get(s).copied().unwrap_or(0);
    for (slot, l) in g.at(s).iter().enumerate() {
        if !l.cost.is_finite() {
            continue;
        }
        let label = u32::try_from(g.index(s, slot)).unwrap_or(NONE);
        out.push(Start {
            cost: l.cost,
            costdiff: l.cost - prefix,
            label,
            shortcut: l.shortcut,
            node: s,
            cache: g.cache_of(label),
            cmd_type,
        });
    }
}

/// Cost of ending the parse at `j` with a final insert-only command.
fn tail_cost(inp: &DpInput<'_>, j: usize) -> f64 {
    let n = inp.lay.n;
    if j >= n {
        return 0.0;
    }
    let ins = insert_code(u32::try_from(n.saturating_sub(j)).unwrap_or(u32::MAX));
    let cmd_type = inp.lay.cmd_type.get(j).copied().unwrap_or(0);
    inp.model.literals(j, n) + inp.model.final_command(cmd_type, ins)
}

/// The cheapest complete parse.
fn backtrack(g: &Graph, inp: &DpInput<'_>) -> Result<Vec<Planned>, Error> {
    let n = inp.lay.n;
    let mut best = (f64::INFINITY, 0u32);
    for j in 0..=n {
        let tail = tail_cost(inp, j);
        for (slot, l) in g.at(j).iter().enumerate() {
            let total = l.cost + tail;
            if total < best.0 {
                best = (total, u32::try_from(g.index(j, slot)).unwrap_or(NONE));
            }
        }
    }
    if !best.0.is_finite() {
        return Err(Error::InvariantViolated("no complete parse"));
    }
    let mut plan = Vec::new();
    let mut x = best.1;
    let end = g.node_of(x);
    while let Some(l) = g.get(x).filter(|l| l.pred != NONE) {
        plan.push(planned(g, x, l)?);
        x = l.pred;
    }
    plan.reverse();
    if end < n {
        plan.push(Planned {
            cmd: Command {
                insert_len: u32::try_from(n.saturating_sub(end))
                    .map_err(|_| Error::InvariantViolated("insert"))?,
                copy_len: 0,
                distance: 0,
                dist_symbol: DistSymbol::Implicit,
            },
            start: end,
            out: 0,
        });
    }
    Ok(plan)
}

/// The command of label `x`.
fn planned(graph: &Graph, index: u32, label: &Label) -> Result<Planned, Error> {
    let end = graph.node_of(index);
    let start = graph.node_of(label.pred);
    let out = usize::try_from(label.len).map_err(|_| Error::InvariantViolated("len"))?;
    let copy_at = end
        .checked_sub(out)
        .filter(|&c| c >= start)
        .ok_or(Error::InvariantViolated("label positions"))?;
    let (copy_len, dist_symbol) = match label.kind {
        KIND_EXPLICIT => (label.len, DistSymbol::Explicit),
        KIND_IMPLICIT => (label.len, DistSymbol::Implicit),
        KIND_DICT => (u32::from(label.word_len), DistSymbol::Explicit),
        code => (label.len, DistSymbol::Cache(code)),
    };
    Ok(Planned {
        cmd: Command {
            insert_len: u32::try_from(copy_at.saturating_sub(start))
                .map_err(|_| Error::InvariantViolated("insert"))?,
            copy_len,
            distance: label.dist,
            dist_symbol,
        },
        start,
        out,
    })
}
