//! Work on several files at the same time.

use std::collections::HashMap;
use std::num::NonZero;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc;
use std::thread::{self, Builder};

/// More threads would hardly make a command faster that also has to load dictionaries.
const MAX_THREADS: usize = 8;

/// How many threads to use.
///
/// Processors often count twice or have slow cores. If all of them were busy, more of the
/// searches for suggestions would reach their time limit.
pub(crate) fn thread_count() -> usize {
    let processors = thread::available_parallelism().map_or(1, NonZero::get);
    processors.div_ceil(2).min(MAX_THREADS)
}

/// Calls `work` for all items on several threads, and `finish` on this thread with one
/// result after another, in the order of the items. Stops at the first error.
pub(crate) fn for_each_in_order<T: Sync, R: Send, E>(
    items: &[T],
    threads: usize,
    work: impl Fn(&T) -> R + Sync,
    mut finish: impl FnMut(&T, R) -> Result<(), E>,
) -> Result<(), E> {
    // This thread can do the work of a single one itself.
    let threads = match threads.min(items.len()) {
        1 => 0,
        threads => threads,
    };
    let next = AtomicUsize::new(0);
    thread::scope(|scope| {
        // The threads wait if `finish` is slow, so that their results do not pile up.
        let (sender, receiver) = mpsc::sync_channel(threads);
        for _ in 0..threads {
            let sender = sender.clone();
            let (next, work) = (&next, &work);
            let run = move || {
                loop {
                    let index = next.fetch_add(1, Ordering::Relaxed);
                    let Some(item) = items.get(index) else { break };
                    // After an error, nobody receives the results any more.
                    if sender.send((index, work(item))).is_err() {
                        break;
                    }
                }
            };
            if Builder::new().spawn_scoped(scope, run).is_err() {
                break;
            }
        }
        drop(sender);

        let mut early = HashMap::new();
        for (index, item) in items.iter().enumerate() {
            let result = loop {
                if let Some(result) = early.remove(&index) {
                    break result;
                }
                match receiver.recv() {
                    Ok((index, result)) => early.insert(index, result),
                    // No thread is left that could have the result.
                    Err(_) => break work(item),
                };
            };
            finish(item, result)?;
        }
        Ok(())
    })
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    #[test]
    fn finishes_the_items_in_their_order() {
        let items: Vec<u64> = (0..50).collect();
        for threads in [0, 1, 2, 8, 100] {
            let mut finished = Vec::new();
            let result = for_each_in_order(
                &items,
                threads,
                |&item| {
                    // Later items are often ready before earlier ones.
                    thread::sleep(Duration::from_micros(item % 7 * 100));
                    item * 2
                },
                |&item, double| {
                    assert_eq!(double, item * 2);
                    finished.push(item);
                    Ok::<_, ()>(())
                },
            );
            assert_eq!(result, Ok(()));
            assert_eq!(finished, items, "{threads} threads");
        }
    }

    #[test]
    fn stops_at_the_first_error() {
        let items: Vec<usize> = (0..5_000).collect();
        for threads in [1, 4] {
            let started = AtomicUsize::new(0);
            let mut finished = Vec::new();
            let result = for_each_in_order(
                &items,
                threads,
                |&item| {
                    started.fetch_add(1, Ordering::Relaxed);
                    thread::sleep(Duration::from_millis(1));
                    if item >= 3 { Err(item) } else { Ok(()) }
                },
                |&item, result| {
                    finished.push(item);
                    result
                },
            );
            assert_eq!(result, Err(3));
            assert_eq!(finished, [0, 1, 2, 3]);
            assert!(started.into_inner() < items.len(), "{threads} threads");
        }
    }
}
