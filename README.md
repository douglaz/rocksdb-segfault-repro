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

# Run with fix (no crash):
cargo run -- --fix
```

## Workaround

Set `allow_concurrent_memtable_write` to `false` when opening the database:

```rust
let mut opts = rocksdb::Options::default();
opts.set_allow_concurrent_memtable_write(false);
```

## Dependencies

Only 4 crates:

- `rocksdb = "0.22.0"` (bundles RocksDB 8.10.0)
- `tikv-jemallocator = "0.5"` (required to trigger the bug)
- `tokio` (async runtime for concurrent tasks)
- `tempfile` (temporary database directory)
