// SPDX-License-Identifier: MIT
#[test]
fn literal_context_matches_reference() {
    for mode in 0..4u32 {
        let m = krapfli::ir::ContextMode::from_bits(mode);
        for p1 in 0..=255u8 {
            for p2 in 0..=255u8 {
                assert_eq!(
                    krapfli::context::literal_context(m, p1, p2),
                    krapfli_fuzz::ref_context(mode, p1, p2),
                    "{mode} {p1} {p2}"
                );
            }
        }
    }
}
