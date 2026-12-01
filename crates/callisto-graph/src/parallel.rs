//! Independent work over the machine's cores, with scoped threads and results in input order.

/// The most threads started, and the fewest items worth giving one.
const MAX_THREADS: usize = 8;
const MIN_ITEMS_PER_THREAD: usize = 32;

/// `work` applied to each of `items`, in order. A short list runs on the calling thread. A panic in `work` is
/// raised again here.
pub(crate) fn map_in_parallel<T: Sync, R: Send>(items: &[T], work: impl Fn(&T) -> R + Sync) -> Vec<R> {
    let threads = std::thread::available_parallelism()
        .map_or(1, usize::from)
        .min(MAX_THREADS);
    let per_thread = items.len().div_ceil(threads).max(MIN_ITEMS_PER_THREAD);
    if items.len() <= per_thread {
        return items.iter().map(&work).collect();
    }
    std::thread::scope(|scope| {
        let workers: Vec<_> = items
            .chunks(per_thread)
            .map(|chunk| scope.spawn(|| chunk.iter().map(&work).collect::<Vec<R>>()))
            .collect();
        workers
            .into_iter()
            .flat_map(|worker| match worker.join() {
                Ok(results) => results,
                Err(panic) => std::panic::resume_unwind(panic),
            })
            .collect()
    })
}

#[cfg(test)]
mod tests;
