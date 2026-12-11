//! Decoding the command, literal, and distance data of a compressed meta-block
//! (RFC 7932 sections 6 and 9.3), recording the IR as it goes.

use crate::bit_reader::BitReader;
use crate::context::{ContextMode, literal_context};
use crate::distance::DistanceParams;
use crate::error::{Budget, Error};
use crate::exec::ExecState;
use crate::ir::{BlockSplit, Command, DistSymbol};
use crate::parse::header::{CategoryHeader, read_block_length};
use crate::prefix::decode::Decoder;
use crate::tables::{COPY_LENGTH, INSERT_LENGTH, distance_context, split_command};

/// Block switching state for one symbol category, recording the split.
pub(crate) struct SplitState {
    num_types: u16,
    decoders: Option<(Decoder, Decoder)>,
    remaining: u32,
    /// `[second_last, last]` block types.
    ring: [u32; 2],
    types: Vec<u8>,
    lengths: Vec<u32>,
}

impl SplitState {
    /// Starts a split from the category header.
    pub(crate) fn new(header: CategoryHeader) -> Self {
        Self {
            num_types: header.num_types,
            decoders: header.decoders,
            remaining: header.first_len,
            ring: [1, 0],
            types: Vec::new(),
            lengths: Vec::new(),
        }
    }

    /// Block type of the next symbol, decoding a block switch when needed.
    pub(crate) fn next(
        &mut self,
        r: &mut BitReader<'_>,
        budget: &mut Budget,
    ) -> Result<u32, Error> {
        if self.remaining == 0 {
            self.switch(r, budget)?;
        } else if self.types.is_empty() {
            budget.push(&mut self.types, 0)?;
            budget.push(&mut self.lengths, 0)?;
        }
        self.remaining = self.remaining.saturating_sub(1);
        if let Some(last) = self.lengths.last_mut() {
            *last = last.saturating_add(1);
        }
        Ok(self.ring[1])
    }

    fn switch(&mut self, r: &mut BitReader<'_>, budget: &mut Budget) -> Result<(), Error> {
        let (type_dec, len_dec) = self.decoders.as_ref().ok_or(Error::BlockSwitch)?;
        let sym = u32::from(type_dec.decode(r)?);
        let len = read_block_length(r, len_dec)?;
        let n = u32::from(self.num_types);
        let mut block_type = match sym {
            0 => self.ring[0],
            1 => self.ring[1].saturating_add(1),
            s => s.saturating_sub(2),
        };
        if block_type >= n {
            block_type = block_type.saturating_sub(n);
        }
        self.ring = [self.ring[1], block_type];
        self.remaining = len;
        budget.push(
            &mut self.types,
            u8::try_from(block_type).map_err(|_| Error::Overflow)?,
        )?;
        budget.push(&mut self.lengths, 0)
    }

    /// The recorded split (the last block truncated to the symbols used).
    pub(crate) fn into_split(self) -> BlockSplit {
        BlockSplit {
            num_types: self.num_types,
            types: self.types,
            lengths: self.lengths,
        }
    }
}

/// Everything needed to decode the body of one compressed meta-block.
pub(crate) struct Body {
    pub(crate) literal: SplitState,
    pub(crate) command: SplitState,
    pub(crate) distance: SplitState,
    pub(crate) params: DistanceParams,
    pub(crate) modes: Vec<ContextMode>,
    pub(crate) literal_map: Vec<u8>,
    pub(crate) distance_map: Vec<u8>,
    pub(crate) literal_trees: Vec<Decoder>,
    pub(crate) command_trees: Vec<Decoder>,
    pub(crate) distance_trees: Vec<Decoder>,
}

/// Mutable decoding state shared across meta-blocks.
pub(crate) struct Machine<'a, 'b> {
    pub(crate) reader: &'b mut BitReader<'a>,
    pub(crate) exec: ExecState<'b>,
    /// Whether to record commands and literals.
    pub(crate) record: bool,
}

/// Commands and literals recorded from one meta-block.
#[derive(Default)]
pub(crate) struct Recorded {
    pub(crate) commands: Vec<Command>,
    pub(crate) literals: Vec<u8>,
}

/// Decodes the body of a meta-block of `len` output bytes.
pub(crate) fn decode_body(
    m: &mut Machine<'_, '_>,
    body: &mut Body,
    len: u32,
) -> Result<Recorded, Error> {
    let mut rec = Recorded::default();
    let mut remaining = len;
    while remaining > 0 {
        let cmd_type = body.command.next(m.reader, m.exec.budget)?;
        let tree = body
            .command_trees
            .get(usize::try_from(cmd_type).map_err(|_| Error::Overflow)?)
            .ok_or(Error::BlockSwitch)?;
        let symbol = tree.decode(m.reader)?;
        let code = split_command(u32::from(symbol)).ok_or(Error::HuffmanSpace)?;
        let insert_len = read_length(m.reader, &INSERT_LENGTH, code.insert_code)?;
        let copy_len = read_length(m.reader, &COPY_LENGTH, code.copy_code)?;
        if insert_len > remaining {
            return Err(Error::BlockLength);
        }
        decode_literals(m, body, insert_len, &mut rec)?;
        remaining = remaining.saturating_sub(insert_len);
        if remaining == 0 {
            let cmd = Command {
                insert_len,
                copy_len: 0,
                distance: 0,
                dist_symbol: DistSymbol::Implicit,
            };
            record(m, &mut rec, cmd)?;
            break;
        }
        let (distance, dist_symbol) = decode_distance(m, body, code.implicit_distance, copy_len)?;
        let produced = m.exec.copy(copy_len, distance, dist_symbol, remaining)?;
        remaining = remaining.saturating_sub(produced);
        let cmd = Command {
            insert_len,
            copy_len,
            distance,
            dist_symbol,
        };
        record(m, &mut rec, cmd)?;
    }
    Ok(rec)
}

fn record(m: &mut Machine<'_, '_>, rec: &mut Recorded, cmd: Command) -> Result<(), Error> {
    if m.record {
        m.exec.budget.push(&mut rec.commands, cmd)?;
    }
    Ok(())
}

fn read_length(
    r: &mut BitReader<'_>,
    table: &[crate::tables::CodeRange],
    code: u32,
) -> Result<u32, Error> {
    let range = table
        .get(usize::try_from(code).map_err(|_| Error::Overflow)?)
        .ok_or(Error::HuffmanSpace)?;
    Ok(range.base.saturating_add(r.read(range.extra_bits)?))
}

fn decode_literals(
    m: &mut Machine<'_, '_>,
    body: &mut Body,
    count: u32,
    rec: &mut Recorded,
) -> Result<(), Error> {
    for _ in 0..count {
        let block_type = body.literal.next(m.reader, m.exec.budget)?;
        let bt = usize::try_from(block_type).map_err(|_| Error::Overflow)?;
        let mode = body.modes.get(bt).copied().ok_or(Error::BlockSwitch)?;
        let (p1, p2) = m.exec.output.last_two();
        let ctx = usize::from(literal_context(mode, p1, p2));
        let index = bt.saturating_mul(64).saturating_add(ctx);
        let tree_id = body
            .literal_map
            .get(index)
            .copied()
            .ok_or(Error::BlockSwitch)?;
        let tree = body
            .literal_trees
            .get(usize::from(tree_id))
            .ok_or(Error::HuffmanSpace)?;
        let byte = u8::try_from(tree.decode(m.reader)?).map_err(|_| Error::Overflow)?;
        m.exec.output.push(byte, m.exec.budget)?;
        if m.record {
            m.exec.budget.push(&mut rec.literals, byte)?;
        }
    }
    Ok(())
}

/// Reads (or infers) the distance of a command; returns it with its symbol kind.
fn decode_distance(
    m: &mut Machine<'_, '_>,
    body: &mut Body,
    implicit: bool,
    copy_len: u32,
) -> Result<(u32, DistSymbol), Error> {
    if implicit {
        let d = m.exec.cache.resolve(0).ok_or(Error::InvalidDistance)?;
        return Ok((d, DistSymbol::Implicit));
    }
    let block_type = body.distance.next(m.reader, m.exec.budget)?;
    let bt = usize::try_from(block_type).map_err(|_| Error::Overflow)?;
    let index = bt
        .saturating_mul(4)
        .saturating_add(distance_context(copy_len));
    let tree_id = body
        .distance_map
        .get(index)
        .copied()
        .ok_or(Error::BlockSwitch)?;
    let tree = body
        .distance_trees
        .get(usize::from(tree_id))
        .ok_or(Error::HuffmanSpace)?;
    let symbol = u32::from(tree.decode(m.reader)?);
    if let Ok(code) = u8::try_from(symbol)
        && code < 16
    {
        let d = m.exec.cache.resolve(code).ok_or(Error::InvalidDistance)?;
        return Ok((d, DistSymbol::Cache(code)));
    }
    let (nbits, base) = body
        .params
        .symbol_base(symbol)
        .ok_or(Error::InvalidDistance)?;
    let extra = m.reader.read(nbits)?;
    let shifted = extra
        .checked_shl(u32::from(body.params.npostfix))
        .ok_or(Error::InvalidDistance)?;
    let d = base.checked_add(shifted).ok_or(Error::InvalidDistance)?;
    Ok((d, DistSymbol::Explicit))
}
