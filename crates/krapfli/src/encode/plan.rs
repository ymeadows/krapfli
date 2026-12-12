//! Planning a compressed meta-block: prefix codes, block switch symbols,
//! context map encodings, and every other open encoding choice.

use crate::checked;
use crate::encode::code_table::CodeTable;
use crate::encode::context_map::{ContextMapEncoding, encode_context_map};
use crate::encode::histogram::{Histograms, num_trees};
use crate::encode::symbols::{
    SwitchPlan, TypeOrder, final_symbol_with_code, plan_switches, plan_switches_ordered,
};
use crate::encode::walk::MetaBlockEnv;
use crate::error::Error;
use crate::interpret::validate::length_codes;
use crate::ir::{BlockSplit, BlockSwitchCodes, CompressedMetaBlock, PrefixCode, PrefixCodes};
use crate::prefix::build::data_cost;
use crate::prefix::optimize::search_code;
use crate::prefix::{CodeEffort, MAX_CODE_LEN, is_valid_code, optimal_code, smooth_for_rle};
use crate::tables::{NUM_BLOCK_LENGTH_SYMBOLS, NUM_COMMAND_SYMBOLS, NUM_LITERAL_SYMBOLS};

/// Block switch plan and codes of one category.
#[derive(Debug, Clone)]
pub(crate) struct SwitchSide {
    pub(crate) plan: SwitchPlan,
    pub(crate) types: CodeTable,
    pub(crate) counts: CodeTable,
}

/// Every encoding decision for one compressed meta-block.
#[derive(Debug, Clone)]
pub(crate) struct Plan {
    pub(crate) switches: [Option<SwitchSide>; 3],
    pub(crate) literal: Vec<CodeTable>,
    pub(crate) command: Vec<CodeTable>,
    pub(crate) distance: Vec<CodeTable>,
    pub(crate) literal_map: Option<ContextMapEncoding>,
    pub(crate) distance_map: Option<ContextMapEncoding>,
    pub(crate) final_symbol: u16,
}

fn splits(mb: &CompressedMetaBlock) -> [&BlockSplit; 3] {
    [&mb.literal_split, &mb.command_split, &mb.distance_split]
}

fn alphabets(mb: &CompressedMetaBlock) -> [u32; 3] {
    let lit = u32::try_from(NUM_LITERAL_SYMBOLS).unwrap_or(256);
    let cmd = u32::try_from(NUM_COMMAND_SYMBOLS).unwrap_or(704);
    [lit, cmd, mb.distance_params.alphabet_size()]
}

fn tree_counts(mb: &CompressedMetaBlock) -> [usize; 3] {
    [
        num_trees(&mb.literal_context_map),
        usize::from(mb.command_split.num_types),
        num_trees(&mb.distance_context_map),
    ]
}

/// Histogram of the symbols a switch plan uses: (block type symbols, count symbols).
fn switch_histograms(plan: &SwitchPlan, num_types: u16) -> Result<(Vec<u32>, Vec<u32>), Error> {
    let zeroed = |len| checked::filled(len, 0u32).ok_or(Error::MemoryLimit);
    let mut types = zeroed(usize::from(num_types).saturating_add(2))?;
    let mut counts = zeroed(NUM_BLOCK_LENGTH_SYMBOLS)?;
    let bump = |v: &mut Vec<u32>, s: u16| {
        if let Some(x) = v.get_mut(usize::from(s)) {
            *x = x.saturating_add(1);
        }
    };
    bump(&mut counts, plan.first_count.symbol);
    for (t, c) in &plan.switches {
        bump(&mut types, *t);
        bump(&mut counts, c.symbol);
    }
    Ok((types, counts))
}

fn context_maps(
    mb: &CompressedMetaBlock,
    effort: CodeEffort,
) -> Result<[Option<ContextMapEncoding>; 2], Error> {
    let mut out = [None, None];
    for (slot, map) in out
        .iter_mut()
        .zip([&mb.literal_context_map, &mb.distance_context_map])
    {
        let n = num_trees(map);
        if n >= 2 {
            let trees = u32::try_from(n).map_err(|_| Error::Overflow)?;
            *slot = Some(
                encode_context_map(map, trees, effort).ok_or(Error::InvalidIr("context map"))?,
            );
        }
    }
    Ok(out)
}

fn optimal(hist: &[u32]) -> Result<PrefixCode, Error> {
    optimal_code(hist, MAX_CODE_LEN).ok_or(Error::InvalidIr("histogram too large"))
}

/// The code minimizing definition plus data bits among the candidates:
/// optimal lengths for `hist`, and for its RLE-smoothed version (with
/// [`CodeEffort::Search`], the result of the header-aware search).
pub(crate) fn best_table(
    hist: &[u32],
    alphabet: u32,
    effort: CodeEffort,
) -> Result<CodeTable, Error> {
    if effort == CodeEffort::Search {
        let code = search_code(hist, alphabet).ok_or(Error::InvalidIr("histogram too large"))?;
        return Ok(CodeTable::with_effort(code, alphabet, effort));
    }
    let mut best = CodeTable::with_effort(optimal(hist)?, alphabet, effort);
    let Some(smoothed) = smooth_for_rle(hist) else {
        return Ok(best);
    };
    let candidate = CodeTable::with_effort(optimal(&smoothed)?, alphabet, effort);
    if candidate.total_bits(hist) < best.total_bits(hist) {
        best = candidate;
    }
    Ok(best)
}

/// Builds a plan with optimal codes for the data (codes in `mb` are ignored).
pub(crate) fn plan_built(
    mb: &CompressedMetaBlock,
    env: &MetaBlockEnv<'_>,
    effort: CodeEffort,
) -> Result<Plan, Error> {
    plan_built_ordered(mb, env, effort, TypeOrder::Next)
}

/// As [`plan_built`], with block type symbols initially chosen by `order`.
pub(crate) fn plan_built_ordered(
    mb: &CompressedMetaBlock,
    env: &MetaBlockEnv<'_>,
    effort: CodeEffort,
    order: TypeOrder,
) -> Result<Plan, Error> {
    let hist = Histograms::collect(mb, env)?;
    let mut switches = [None, None, None];
    for (slot, split) in switches.iter_mut().zip(splits(mb)) {
        if split.num_types < 2 {
            continue;
        }
        let plan = plan_switches_ordered(split, None, order)?;
        let (th, ch) = switch_histograms(&plan, split.num_types)?;
        let types = best_table(&th, u32::from(split.num_types).saturating_add(2), effort)?;
        let counts = best_table(&ch, 26, effort)?;
        *slot = Some(SwitchSide {
            plan,
            types,
            counts,
        });
    }
    let [la, ca, da] = alphabets(mb);
    let tables = |hs: &[Vec<u32>], alphabet: u32| -> Result<Vec<CodeTable>, Error> {
        hs.iter().map(|h| best_table(h, alphabet, effort)).collect()
    };
    let [literal_map, distance_map] = context_maps(mb, effort)?;
    Ok(Plan {
        switches,
        literal: tables(&hist.literal, la)?,
        command: tables(&hist.command, ca)?,
        distance: tables(&hist.distance, da)?,
        literal_map,
        distance_map,
        final_symbol: hist.final_symbol.unwrap_or(0),
    })
}

/// The switch codes of category `i`, if they are present and valid.
fn usable_switch_codes(codes: &PrefixCodes, i: usize, num_types: u16) -> Option<&BlockSwitchCodes> {
    let side = match i {
        0 => codes.literal_switch.as_ref(),
        1 => codes.command_switch.as_ref(),
        _ => codes.distance_switch.as_ref(),
    }?;
    let type_alphabet = usize::from(num_types).saturating_add(2);
    let ok = is_valid_code(&side.types, type_alphabet)
        && is_valid_code(&side.counts, NUM_BLOCK_LENGTH_SYMBOLS);
    ok.then_some(side)
}

/// The first `count` codes of `list`, if they are all valid.
fn usable_trees(list: &[PrefixCode], count: usize, alphabet: u32) -> Option<&[PrefixCode]> {
    let trees = list.get(..count)?;
    let size = usize::try_from(alphabet).ok()?;
    trees
        .iter()
        .all(|c| is_valid_code(c, size))
        .then_some(trees)
}

fn kept_switches(
    mb: &CompressedMetaBlock,
    codes: &PrefixCodes,
    effort: CodeEffort,
) -> Option<[Option<SwitchSide>; 3]> {
    let mut out = [None, None, None];
    for (i, (slot, split)) in out.iter_mut().zip(splits(mb)).enumerate() {
        if split.num_types < 2 {
            continue;
        }
        let side = usable_switch_codes(codes, i, split.num_types)?;
        let plan = plan_switches(split, Some((&side.types, &side.counts))).ok()?;
        let (th, ch) = switch_histograms(&plan, split.num_types).ok()?;
        data_cost(&th, &side.types)?;
        data_cost(&ch, &side.counts)?;
        let types = CodeTable::with_effort(
            side.types.clone(),
            u32::from(split.num_types).saturating_add(2),
            effort,
        );
        let counts = CodeTable::with_effort(side.counts.clone(), 26, effort);
        *slot = Some(SwitchSide {
            plan,
            types,
            counts,
        });
    }
    Some(out)
}

/// Builds a plan that reuses `codes`; `None` if they cannot code the data.
pub(crate) fn plan_kept(
    mb: &CompressedMetaBlock,
    env: &MetaBlockEnv<'_>,
    codes: &PrefixCodes,
    effort: CodeEffort,
) -> Result<Option<Plan>, Error> {
    crate::interpret::validate::validate_structure(mb)?;
    let [la, ca, da] = alphabets(mb);
    let [nl, nc, nd] = tree_counts(mb);
    let (Some(lit), Some(cmd), Some(dist)) = (
        usable_trees(&codes.literal, nl, la),
        usable_trees(&codes.command, nc, ca),
        usable_trees(&codes.distance, nd, da),
    ) else {
        return Ok(None);
    };
    let Some(switches) = kept_switches(mb, codes, effort) else {
        return Ok(None);
    };
    let final_symbol = match mb.commands.last().filter(|c| c.copy_len == 0) {
        Some(cmd_last) => {
            let block_type = usize::from(mb.command_split.types.last().copied().unwrap_or(0));
            let (ins_code, _) = length_codes(cmd_last)?;
            let Some(code) = cmd.get(block_type) else {
                return Ok(None);
            };
            match final_symbol_with_code(ins_code, code) {
                Some(s) => Some(s),
                None => return Ok(None),
            }
        }
        None => None,
    };
    let hist = Histograms::collect_with(mb, env, Some(final_symbol.unwrap_or(0)))?;
    let covered = |hs: &[Vec<u32>], cs: &[PrefixCode]| {
        hs.iter().zip(cs).all(|(h, c)| data_cost(h, c).is_some())
    };
    if !(covered(&hist.literal, lit)
        && covered(&hist.command, cmd)
        && covered(&hist.distance, dist))
    {
        return Ok(None);
    }
    let tables = |cs: &[PrefixCode], alphabet: u32| -> Vec<CodeTable> {
        cs.iter()
            .map(|c| CodeTable::with_effort(c.clone(), alphabet, effort))
            .collect()
    };
    let [literal_map, distance_map] = context_maps(mb, effort)?;
    Ok(Some(Plan {
        switches,
        literal: tables(lit, la),
        command: tables(cmd, ca),
        distance: tables(dist, da),
        literal_map,
        distance_map,
        final_symbol: final_symbol.unwrap_or(0),
    }))
}

/// The codes of a plan, in IR form (to reuse them as "kept" codes).
pub(crate) fn plan_codes(plan: &Plan) -> PrefixCodes {
    let side = |s: &Option<SwitchSide>| {
        s.as_ref().map(|s| BlockSwitchCodes {
            types: s.types.code().clone(),
            counts: s.counts.code().clone(),
        })
    };
    let list = |t: &[CodeTable]| t.iter().map(|c| c.code().clone()).collect();
    PrefixCodes {
        literal_switch: side(&plan.switches[0]),
        command_switch: side(&plan.switches[1]),
        distance_switch: side(&plan.switches[2]),
        literal: list(&plan.literal),
        command: list(&plan.command),
        distance: list(&plan.distance),
    }
}

/// Rebuilds optimal codes for the symbol choices already made by `plan`.
pub(crate) fn plan_rebuilt(
    mb: &CompressedMetaBlock,
    env: &MetaBlockEnv<'_>,
    plan: &Plan,
    effort: CodeEffort,
) -> Result<Plan, Error> {
    let hist = Histograms::collect_with(mb, env, Some(plan.final_symbol))?;
    let mut switches = [None, None, None];
    for ((slot, old), split) in switches.iter_mut().zip(&plan.switches).zip(splits(mb)) {
        let Some(old) = old else {
            continue;
        };
        let (th, ch) = switch_histograms(&old.plan, split.num_types)?;
        let types = best_table(&th, u32::from(split.num_types).saturating_add(2), effort)?;
        let counts = best_table(&ch, 26, effort)?;
        *slot = Some(SwitchSide {
            plan: old.plan.clone(),
            types,
            counts,
        });
    }
    let [la, ca, da] = alphabets(mb);
    let tables = |hs: &[Vec<u32>], alphabet: u32| -> Result<Vec<CodeTable>, Error> {
        hs.iter().map(|h| best_table(h, alphabet, effort)).collect()
    };
    // Context maps do not depend on the codes; recompute only for a higher effort.
    let [literal_map, distance_map] = if effort == CodeEffort::Search {
        context_maps(mb, effort)?
    } else {
        [plan.literal_map.clone(), plan.distance_map.clone()]
    };
    Ok(Plan {
        switches,
        literal: tables(&hist.literal, la)?,
        command: tables(&hist.command, ca)?,
        distance: tables(&hist.distance, da)?,
        literal_map,
        distance_map,
        final_symbol: plan.final_symbol,
    })
}
