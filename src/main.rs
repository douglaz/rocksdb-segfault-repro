//! Minimal reproduction of segfault in RocksDB 8.10.0 (rocksdb crate 0.22.0).
//!
//! Concurrent transactions on OptimisticTransactionDB cause a NULL MemTable
//! crash in ConcurrentArena when `allow_concurrent_memtable_write` is true
//! (the default).
//!
//! Run with default (crashes):
//!     cargo run
//!
//! Run with fix (no crash):
//!     cargo run -- --fix

use tikv_jemallocator::Jemalloc;

#[global_allocator]
static GLOBAL: Jemalloc = Jemalloc;

use std::sync::Arc;
use std::time::Duration;

use rocksdb::{
    Direction, ErrorKind, IteratorMode, OptimisticTransactionDB, OptimisticTransactionOptions,
    Options, PrefixRange, ReadOptions, SingleThreaded, WriteOptions,
};

fn main() {
    let fix = std::env::args().any(|a| a == "--fix");

    let rt = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .unwrap();

    rt.block_on(async move {
        run_stress_test(fix).await;
    });
}

async fn run_stress_test(fix: bool) {
    let tmp_dir = tempfile::tempdir().unwrap();
    let db_path = tmp_dir.path().join("stress-test.db");

    println!("Opening OptimisticTransactionDB at {:?}", db_path);
    println!(
        "allow_concurrent_memtable_write = {}",
        if fix {
            "false (FIX)"
        } else {
            "true (DEFAULT - will crash)"
        }
    );

    let mut opts = Options::default();
    opts.create_if_missing(true);
    if fix {
        opts.set_allow_concurrent_memtable_write(false);
    }

    let db: OptimisticTransactionDB<SingleThreaded> =
        OptimisticTransactionDB::open(&opts, &db_path).unwrap();

    let db = Arc::new(db);

    let num_clients = 4;
    let writes_per_client = 1000;
    let rounds = 100;

    println!(
        "Starting: {} clients x {} writes x {} rounds",
        num_clients, writes_per_client, rounds
    );

    for round in 0..rounds {
        let mut handles = Vec::new();

        // Concurrent writers
        for client_id in 0..num_clients {
            let db = Arc::clone(&db);
            let handle = tokio::spawn(async move {
                let prefix = format!("client_{:02}_", client_id);

                for i in 0..writes_per_client {
                    let mut opt_tx_opts = OptimisticTransactionOptions::default();
                    opt_tx_opts.set_snapshot(true);

                    let mut write_opts = WriteOptions::default();
                    write_opts.set_sync(true);

                    let tx = db.transaction_opt(&write_opts, &opt_tx_opts);

                    let key = format!("{}key_{:08}", prefix, i);
                    let value = format!("value_{}_round_{}", i, round);

                    let _existing = tx.snapshot().get(key.as_bytes()).unwrap();
                    tx.put(key.as_bytes(), value.as_bytes()).unwrap();

                    tokio::task::block_in_place(|| match tx.commit() {
                        Ok(()) => {}
                        Err(e) => match e.kind() {
                            ErrorKind::Busy
                            | ErrorKind::TryAgain
                            | ErrorKind::MergeInProgress
                            | ErrorKind::TimedOut => {}
                            _ => panic!("Unexpected commit error: {:?}", e),
                        },
                    });
                }
            });
            handles.push(handle);
        }

        // Concurrent readers
        for client_id in 0..num_clients {
            let db = Arc::clone(&db);
            let handle = tokio::spawn(async move {
                let prefix = format!("client_{:02}_", client_id);
                for _ in 0..100 {
                    let mut opt_tx_opts = OptimisticTransactionOptions::default();
                    opt_tx_opts.set_snapshot(true);
                    let write_opts = WriteOptions::default();

                    let tx = db.transaction_opt(&write_opts, &opt_tx_opts);
                    let mut read_opts = ReadOptions::default();
                    read_opts.set_iterate_range(PrefixRange(prefix.as_bytes().to_vec()));
                    let iter = tx.snapshot().iterator_opt(
                        IteratorMode::From(prefix.as_bytes(), Direction::Forward),
                        read_opts,
                    );
                    for item in iter {
                        let (key, _) = item.unwrap();
                        if !key.starts_with(prefix.as_bytes()) {
                            break;
                        }
                    }
                    tokio::time::sleep(Duration::from_micros(100)).await;
                }
            });
            handles.push(handle);
        }

        for handle in handles {
            handle.await.unwrap();
        }

        if (round + 1) % 10 == 0 {
            println!("Round {}/{} completed", round + 1, rounds);
        }
    }

    println!("Stress test completed successfully!");
}
