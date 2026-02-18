# RocksDB 8.10.0 Segfault Reproduction

Minimal reproduction of a segfault in RocksDB 8.10.0 (`rocksdb` crate v0.22.0, `librocksdb-sys` v0.16.0+8.10.0).

## Bug

Concurrent transactions on `OptimisticTransactionDB` cause a NULL MemTable crash in `ConcurrentArena` when `allow_concurrent_memtable_write` is `true` (the default).

The crash requires **jemalloc** (`tikv-jemallocator`) to reproduce — it does not segfault with the system allocator.

## Reproduce

```bash
# Enter dev shell (provides Rust toolchain + native deps)
nix develop

# Run with default settings (crashes):
cargo run

# Run with workaround (no crash):
cargo run -- --fix
```

## Results

| `rocksdb` crate | Bundled RocksDB C++ | Result |
|---|---|---|
| v0.22.0 | 8.10.0 | **Segfault** (exit 139) immediately |
| v0.24.0 | 10.4.2 | Passes all 100 rounds |

To test with v0.24.0, change `rocksdb = "0.22.0"` to `rocksdb = "0.24.0"` in `Cargo.toml`.

## Likely Root Cause

The jemalloc feature in `rust-rocksdb` < 0.24.0 was not properly linking jemalloc into the RocksDB C++ build ([rust-rocksdb#863](https://github.com/rust-rocksdb/rust-rocksdb/issues/863)). RocksDB was built expecting glibc's `malloc_usable_size` behavior while jemalloc was the actual runtime allocator, corrupting `ConcurrentArena`'s memory tracking. Fixed in rust-rocksdb v0.24.0 ([#989](https://github.com/rust-rocksdb/rust-rocksdb/pull/989), [#1026](https://github.com/rust-rocksdb/rust-rocksdb/pull/1026)).

Additionally, RocksDB 9.4.0 reworked the concurrent memtable write path ([facebook/rocksdb#12545](https://github.com/facebook/rocksdb/pull/12545)) which may have also addressed the race.

## Workaround

Set `allow_concurrent_memtable_write` to `false` when opening the database:

```rust
let mut opts = rocksdb::Options::default();
opts.set_allow_concurrent_memtable_write(false);
```

## Fix

Upgrade to `rocksdb` crate v0.24.0 or later.

## Dependencies

Only 4 crates:

- `rocksdb = "0.22.0"` (bundles RocksDB 8.10.0)
- `tikv-jemallocator = "0.5"` (required to trigger the bug)
- `tokio` (async runtime for concurrent tasks)
- `tempfile` (temporary database directory)
