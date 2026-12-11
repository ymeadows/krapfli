//! A prefix code ready for output: its chosen definition encoding and the
//! canonical codeword of every symbol.

use crate::bit_writer::BitSink;
use crate::ir::PrefixCode;
use crate::prefix::write::write_encoding;
use crate::prefix::{PrefixCodeEncoding, canonical_codes, choose_encoding, symbol_cost};

/// A prefix code with precomputed codewords and definition encoding.
#[derive(Debug, Clone)]
pub(crate) struct CodeTable {
    code: PrefixCode,
    alphabet: u32,
    encoding: PrefixCodeEncoding,
    codewords: Vec<u16>,
}

impl CodeTable {
    /// Prepares `code` (which must be valid) over an alphabet of `alphabet` symbols.
    pub(crate) fn new(code: PrefixCode, alphabet: u32) -> Self {
        let encoding = choose_encoding(&code, alphabet);
        let codewords = match &code {
            PrefixCode::Single(_) => Vec::new(),
            PrefixCode::Lengths(l) => canonical_codes(l),
        };
        Self {
            code,
            alphabet,
            encoding,
            codewords,
        }
    }

    /// The underlying code.
    pub(crate) fn code(&self) -> &PrefixCode {
        &self.code
    }

    /// Bits of the code definition.
    pub(crate) fn encoding_bits(&self) -> u64 {
        self.encoding.bits()
    }

    /// Bits to code `histogram`, or `None` if a used symbol is not coded.
    pub(crate) fn data_bits(&self, histogram: &[u32]) -> Option<u64> {
        crate::prefix::build::data_cost(histogram, &self.code)
    }

    /// Writes the code definition.
    pub(crate) fn write_definition<S: BitSink>(&self, sink: &mut S) {
        write_encoding(sink, &self.encoding, self.alphabet);
    }

    /// Writes one symbol (nothing for a one-symbol code).
    pub(crate) fn write_symbol<S: BitSink>(&self, sink: &mut S, symbol: usize) {
        let len = symbol_cost(&self.code, symbol).unwrap_or(0);
        if len == 0 {
            return;
        }
        let word = self.codewords.get(symbol).copied().unwrap_or(0);
        sink.put(u32::from(len), u64::from(word));
    }
}

#[cfg(test)]
#[allow(
    clippy::arithmetic_side_effects,
    clippy::as_conversions,
    clippy::cast_possible_truncation
)]
mod tests {
    use super::*;
    use crate::bit_writer::BitCounter;

    #[test]
    fn single_symbol_costs_nothing() {
        let t = CodeTable::new(PrefixCode::Single(3), 10);
        let mut c = BitCounter::new(0);
        t.write_symbol(&mut c, 3);
        assert_eq!(c.bit_len(), 0);
        assert_eq!(t.encoding_bits(), 2 + 2 + 4);
        assert_eq!(t.data_bits(&[0, 0, 0, 9]), Some(0));
        assert_eq!(t.code(), &PrefixCode::Single(3));
    }
}
