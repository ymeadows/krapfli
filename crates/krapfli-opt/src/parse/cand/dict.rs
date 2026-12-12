//! Static dictionary candidates from the matcher and from the seed parse.

use super::Evaluator;
use crate::parse::DictMatch;
use crate::parse::codes::{copy_code, dictionary_bytes, distance_context};
use crate::parse::graph::{Graph, KIND_DICT, Start};

impl Evaluator<'_> {
    /// Loads the valid static dictionary references from the matcher and from
    /// the seed parse.
    pub(super) fn load_dictionary(&mut self) {
        self.dict.clear();
        if let Some(m) = self.inp.dict {
            m.matches_at(self.data, self.abs, &mut self.dict);
        }
        let seeds = self.inp.seed_dict;
        while seeds.get(self.seed_at).is_some_and(|x| x.0 < self.s) {
            self.seed_at = self.seed_at.saturating_add(1);
        }
        let mut k = self.seed_at;
        while let Some(&(pos, len, copy_len, word_offset)) = seeds.get(k) {
            if pos != self.s {
                break;
            }
            self.dict.push(DictMatch {
                len,
                copy_len,
                word_offset,
            });
            k = k.saturating_add(1);
        }
        let mut dict = core::mem::take(&mut self.dict);
        dict.retain(|dm| self.dict_valid(dm));
        self.dict = dict;
    }

    /// Relaxes the loaded dictionary references.
    pub(super) fn dictionary(&self, g: &mut Graph, starts: &[Start]) -> u32 {
        let mut longest = 0u32;
        for dm in &self.dict {
            longest = longest.max(dm.len);
            self.dict_one(g, starts, dm);
        }
        longest
    }

    /// True when `dm` reproduces the data at the current position.
    fn dict_valid(&self, dm: &DictMatch) -> bool {
        if dm.len == 0 || dm.len > self.avail {
            return false;
        }
        let Some(word) = dictionary_bytes(dm.copy_len, dm.word_offset) else {
            return false;
        };
        let end = self
            .abs
            .saturating_add(usize::try_from(dm.len).unwrap_or(usize::MAX));
        word.bytes().len() == usize::try_from(dm.len).unwrap_or(0)
            && self.data.get(self.abs..end) == Some(word.bytes())
    }

    fn dict_one(&self, g: &mut Graph, starts: &[Start], dm: &DictMatch) {
        let model = self.inp.model;
        let Some(dist) = self
            .max_dist
            .checked_add(1)
            .and_then(|d| d.checked_add(dm.word_offset))
        else {
            return;
        };
        let ctx = distance_context(dm.copy_len);
        let dcost = model.explicit_distance(model.dist_tree(self.dist_type, ctx), dist);
        let (a, t) = self
            .best_a
            .get(copy_code(dm.copy_len))
            .copied()
            .unwrap_or_default();
        let Some(st) = starts.get(t) else {
            return;
        };
        let mut arr = Self::arrival_from(st, a + dcost, None);
        arr.dist = dist;
        arr.len = dm.len;
        arr.kind = KIND_DICT;
        arr.word_len = u8::try_from(dm.copy_len).unwrap_or(0);
        g.relax(
            self.s.saturating_add(usize::try_from(dm.len).unwrap_or(0)),
            &arr,
        );
    }
}
