# Changes to re_rav1d

This is `re_rav1d` 0.1.3 as published on crates.io, kept here so that it can be
mended. Its authors and licence are unchanged: see `COPYING`.

It is not the published version in these ways:

- `Cargo.toml` is written anew, and only the Rust sources are kept: the
  assembly, the C headers, the build script, the README and the examples are left out, as
  the app builds without assembly.
- Trailing spaces are taken off and the copyright sign in `COPYING` is written
  `(c)`, as this repository holds its files.
- A Golomb code of 32 bits wraps to the largest number, as it does in dav1d,
  where overflow checks stopped the decoding thread and left its caller
  waiting for ever.
