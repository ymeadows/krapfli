# krapfli research log

Each entry states a hypothesis, what was changed, how it was measured, and the verdict.
Unsuccessful experiments stay in the log.

## D-001: Architecture decision (December 11, 2026)

**Decision.** krapfli is built around an intermediate representation (IR) of a Brotli
stream: commands, literals, block splits, context modes, context maps, distance
parameters, and optional prefix codes. Any valid RFC 7932 stream can be parsed into the
IR, the IR can be interpreted back to bytes, and the IR can be serialized to a stream.
Optimizers are IR to IR transformations whose benefit is measured in exact serialized bits.

**Why not a faithful Rust port of the C quality 11 pipeline.** The baseline does not need
to match the C encoder byte for byte, and krapfli may call the unmodified C encoder for
the baseline. Seeding from the C encoder's quality 11 stream gives three things at once:

1. A guarantee that the result is never larger than the baseline (keep the smaller).
2. A strong starting cost model for krapfli's own optimal parser (the real symbol
   statistics, block structure, and context maps of a good encoding).
3. `--recompress` for free, since any existing .br file is just another seed.

It also keeps the Rust code small, pure, and verifiable, which matters for the Anneal and
Lean proof targets, and lets every optimization be measured in isolation against true bit
counts instead of estimated entropy.

**Risks.** Optimizers that only polish a q11 parse may get stuck near its local optimum.
Mitigation: krapfli's own parser regenerates the full command sequence from scratch under
the learned cost model, so the seed influences only the initial statistics.
