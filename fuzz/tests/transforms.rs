// SPDX-License-Identifier: MIT
//! Exhaustive comparison of every (word, transform) pair with the C reference.
#[test]
fn all_dictionary_transforms_match_reference() {
    let mut checked = 0u64;
    for len in 4..=24u32 {
        let bits = krapfli::dictionary::size_bits(len).unwrap();
        for index in 0..(1u32 << bits) {
            let word = krapfli::dictionary::word(len, index).unwrap();
            for id in 0..121u32 {
                let mine = krapfli::transform::apply(word, id).map(|t| t.bytes().to_vec());
                let theirs = krapfli_fuzz::ref_transform(len, index, id);
                assert_eq!(mine, theirs, "len {len} index {index} transform {id}");
                assert_eq!(
                    krapfli::transform::transformed_len(usize::try_from(len).unwrap(), id),
                    theirs.as_ref().map(Vec::len),
                    "transformed_len len {len} transform {id}"
                );
                checked += 1;
            }
        }
    }
    println!("checked {checked}");
}
