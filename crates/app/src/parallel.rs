//! Work split over the machine's cores (T-674): a large scene's elements are
//! each made ready for the 3D view on their own.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Mutex, PoisonError};

/// How many threads to split work over.
pub(crate) fn threads() -> usize {
    std::thread::available_parallelism().map_or(1, usize::from)
}

/// `f` of each of `items`, in their order, worked out on several threads.
pub(crate) fn map<T: Send, R: Send>(items: Vec<T>, f: impl Fn(T) -> R + Sync) -> Vec<R> {
    let count = items.len();
    let waiting = Mutex::new(items.into_iter().enumerate());
    let next = || {
        waiting
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .next()
    };
    let done = Mutex::new(Vec::with_capacity(count));
    let started = AtomicUsize::new(0);
    std::thread::scope(|scope| {
        for _ in 0..threads().min(count) {
            started.fetch_add(1, Ordering::Relaxed);
            scope.spawn(|| {
                while let Some((index, item)) = next() {
                    let result = f(item);
                    done.lock()
                        .unwrap_or_else(PoisonError::into_inner)
                        .push((index, result));
                }
            });
        }
    });
    let mut done = done.into_inner().unwrap_or_else(PoisonError::into_inner);
    done.sort_unstable_by_key(|(index, _)| *index);
    done.into_iter().map(|(_, result)| result).collect()
}

#[cfg(test)]
mod tests {
    #[test]
    fn results_are_in_the_order_of_the_items() {
        let items: Vec<u64> = (0..1000).collect();
        let doubled: Vec<u64> = items.iter().map(|i| i * 2).collect();
        assert_eq!(super::map(items, |i| i * 2), doubled);
        assert!(super::map(Vec::<u64>::new(), |i| i).is_empty());
    }
}
