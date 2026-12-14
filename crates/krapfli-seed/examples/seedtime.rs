// SPDX-License-Identifier: MIT
//! Times the encoder over files: `seedtime QUALITY LGWIN FILE...` prints the
//! total compressed size. With `SEEDTIME_C` set it runs the C encoder
//! (`krapfli-cref`) instead, for comparison.
#![allow(
    clippy::disallowed_methods,
    reason = "test code may use panicking and unbounded-allocation std APIs"
)]
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<std::ffi::OsString> = std::env::args_os().skip(1).collect();
    let (Some(q), Some(w)) = (args.first(), args.get(1)) else {
        return Err("usage: seedtime QUALITY LGWIN FILE...".into());
    };
    let quality: u8 = q.to_string_lossy().parse()?;
    let lgwin: u8 = w.to_string_lossy().parse()?;
    let params = krapfli_seed::Params::new(quality, lgwin)?;
    let oracle = krapfli_cref::Params::new(quality, lgwin)?;
    let use_c = std::env::var_os("SEEDTIME_C").is_some();
    let mut total = 0usize;
    for path in args.iter().skip(2) {
        let data = std::fs::read(path)?;
        let out = if use_c {
            krapfli_cref::compress(&data, &oracle)?
        } else {
            krapfli_seed::compress(&data, &params)?
        };
        total = total.saturating_add(out.len());
    }
    println!("{total}");
    Ok(())
}
