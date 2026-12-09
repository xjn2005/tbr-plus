# Stardict compatibility patch

This directory contains Stardict 0.2.2 from its published crates.io package,
corresponding to upstream commit `0e446897bbc31ceae34051435a99f79ec28eb6ea`.
The source files and upstream README are copied verbatim. The package is
licensed under GPL-2.0-only, with the license text included in `LICENSE`.

The local manifest uses Rusqlite 0.41.1 with `bundled` and `fallible_uint`.
This keeps dictionary caching and the application on one patched SQLite
library, addressing RUSTSEC-2026-0459. The published Stardict 0.2.3 still
requires Rusqlite 0.38, so it cannot share that library.

Replace this patch with an upstream release when its Rusqlite requirement
accepts the application's patched version, after running the dictionary cache
reopen test and the application's database tests.

The package can be found at https://crates.io/crates/stardict/0.2.2 and its
upstream repository at https://github.com/zangloo/stardict.
