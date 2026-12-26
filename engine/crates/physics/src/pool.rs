//! A fixed set of worker threads. Running a job does not allocate.

use std::sync::{Condvar, Mutex, OnceLock};

type Job = &'static (dyn Fn() + Sync);

struct State {
    job: Option<Job>,
    generation: u64,
    pending: usize,
}

pub(crate) struct Pool {
    state: Mutex<State>,
    start: Condvar,
    done: Condvar,
    /// Held by the one world that is using the workers.
    pub(crate) caller: Mutex<()>,
    workers: OnceLock<usize>,
}

static POOL: Pool = Pool {
    state: Mutex::new(State { job: None, generation: 0, pending: 0 }),
    start: Condvar::new(),
    done: Condvar::new(),
    caller: Mutex::new(()),
    workers: OnceLock::new(),
};

pub(crate) fn pool() -> &'static Pool {
    &POOL
}

impl Pool {
    fn workers(&'static self) -> usize {
        *self.workers.get_or_init(|| {
            let cores = std::thread::available_parallelism().map_or(1, |n| n.get()).min(8);
            (1..cores)
                .filter(|_| std::thread::Builder::new().spawn(move || self.work()).is_ok())
                .count()
        })
    }

    fn work(&self) {
        let mut seen = 0;
        loop {
            let mut s = self.state.lock().unwrap();
            while s.generation == seen {
                s = self.start.wait(s).unwrap();
            }
            seen = s.generation;
            let job = s.job;
            drop(s);
            if let Some(job) = job {
                // A panicking job must not leave the caller waiting for ever.
                if std::panic::catch_unwind(std::panic::AssertUnwindSafe(job)).is_err() {
                    std::process::abort();
                }
            }
            let mut s = self.state.lock().unwrap();
            s.pending -= 1;
            if s.pending == 0 {
                self.done.notify_one();
            }
        }
    }

    /// Run `job` on every worker and on this thread. Returns false, having done
    /// nothing, if there are no workers or another world is using them.
    pub(crate) fn try_run(&'static self, job: &(dyn Fn() + Sync)) -> bool {
        let workers = self.workers();
        if workers == 0 {
            return false;
        }
        let Ok(_caller) = self.caller.try_lock() else { return false };
        // SAFETY: this function does not return until every worker has finished
        // with the job, so the borrow outlives all uses of it.
        let shared: Job = unsafe { std::mem::transmute::<&(dyn Fn() + Sync), Job>(job) };
        {
            let mut s = self.state.lock().unwrap();
            s.job = Some(shared);
            s.generation += 1;
            s.pending = workers;
        }
        self.start.notify_all();
        let mine = std::panic::catch_unwind(std::panic::AssertUnwindSafe(job));
        let mut s = self.state.lock().unwrap();
        while s.pending != 0 {
            s = self.done.wait(s).unwrap();
        }
        s.job = None;
        drop(s);
        if mine.is_err() {
            std::process::abort();
        }
        true
    }
}
