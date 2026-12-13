// SPDX-License-Identifier: MIT
//! Diagnostics: the bits the parser's cost model assigns to a parse.

use super::ParseConfig;
use super::codes::{copy_code, distance_context, insert_code};
use super::layout::{Layout, max_distance, window_max};
use super::model::{CostModel, LiteralPrefix, ModelOptions};
use crate::types::Error;
use krapfli::MetaBlockEnv;
use krapfli::ir::{CompressedMetaBlock, DistSymbol};

/// Bits a cost model assigns to a parse, by category.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Predicted {
    /// Literal symbols.
    pub literals: f64,
    /// Command symbols with insert and copy extra bits.
    pub commands: f64,
    /// Distance symbols with extra bits.
    pub distances: f64,
}

/// The cost the parser assigns to `parse` when its model is built from
/// `source` (the meta-block [`super::reparse_with`] starts from). Both must
/// produce the same bytes at `env.start`.
///
/// # Errors
/// Core errors for an invalid meta-block.
pub fn predict(
    source: &CompressedMetaBlock,
    parse: &CompressedMetaBlock,
    env: &MetaBlockEnv<'_>,
    cfg: &ParseConfig,
) -> Result<Predicted, Error> {
    let lay = Layout::of(source, env)?;
    let opts = ModelOptions {
        mode: cfg.cost_mode,
        missing_penalty: cfg.missing_penalty,
        perturb: None,
    };
    let model = CostModel::build(source, env, opts)?;
    let prefix = LiteralPrefix::new(&model, &lay, env, (0, lay.n))?;
    let window = window_max(env.window_bits)?;
    let mut out = Predicted::default();
    let mut pos = 0usize;
    let last = parse.commands.len().saturating_sub(1);
    for (i, cmd) in parse.commands.iter().enumerate() {
        let ins = usize::try_from(cmd.insert_len).unwrap_or(0);
        let cmd_type = lay.cmd_type.get(pos).copied().unwrap_or(0);
        let at = pos.saturating_add(ins);
        out.literals += prefix.literals(pos, at);
        let icode = insert_code(cmd.insert_len);
        if cmd.copy_len == 0 && i == last {
            out.commands += model.final_command(cmd_type, icode);
            break;
        }
        let implicit = cmd.dist_symbol == DistSymbol::Implicit;
        out.commands += model.command(cmd_type, icode, copy_code(cmd.copy_len), implicit);
        let tree = model.dist_tree(
            lay.dist_type.get(at).copied().unwrap_or(0),
            distance_context(cmd.copy_len),
        );
        out.distances += match cmd.dist_symbol {
            DistSymbol::Implicit => 0.0,
            DistSymbol::Cache(k) => model.dist_symbol(tree, usize::from(k)),
            DistSymbol::Explicit => model.explicit_distance(tree, cmd.distance),
        };
        let produced = if cmd.distance > max_distance(env, window, at) {
            super::layout::copy_output(cmd, env, window, at)?
        } else {
            usize::try_from(cmd.copy_len).unwrap_or(0)
        };
        pos = at.saturating_add(produced);
    }
    Ok(out)
}
