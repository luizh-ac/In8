//! The run queue: batches of planned tasks run one task at a time on a worker thread, in the order
//! they were added. More batches can be added while it runs, and tasks that haven't started can be
//! taken out. Progress goes out as `QueueEvent`s, not tied to the screen that asked for the run.

use std::collections::{HashSet, VecDeque};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;

use serde::Serialize;

use crate::runner::{Executor, RunEvent, RunOptions, Task, TaskStatus};

/// A task as the queue screen first shows it, before it runs.
/// Mirrored in `src/lib/types.ts` (`QueuedTask`).
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct QueuedTask {
    pub task_id: String,
    pub label: String,
    pub command: String,
}

/// Mirrored in `src/lib/types.ts` (`QueueEvent`).
#[derive(Debug, Clone, Serialize)]
#[serde(
    tag = "event",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum QueueEvent {
    Added {
        batch: u64,
        dry_run: bool,
        tasks: Vec<QueuedTask>,
    },
    TaskStarted {
        batch: u64,
        task_id: String,
        command: String,
    },
    Output {
        batch: u64,
        task_id: String,
        line: String,
    },
    TaskFinished {
        batch: u64,
        task_id: String,
        status: TaskStatus,
        exit_code: Option<i32>,
    },
    /// Taken out of the queue before they started.
    Cancelled { batch: u64, task_ids: Vec<String> },
    /// Nothing of the batch is left to run.
    BatchFinished { batch: u64 },
    /// The queue is empty and the worker stopped.
    Idle,
}

pub type Emit = Arc<dyn Fn(QueueEvent) + Send + Sync>;

struct Queued {
    batch: u64,
    options: RunOptions,
    task: Task,
}

#[derive(Default)]
struct QueueState {
    pending: VecDeque<Queued>,
    /// A worker thread is running (it stops when `pending` empties).
    busy: bool,
    /// The batch of the task running now.
    current: Option<u64>,
    last_batch: u64,
}

impl QueueState {
    fn has_pending(&self, batch: u64) -> bool {
        self.pending.iter().any(|queued| queued.batch == batch)
    }
}

#[derive(Default)]
pub struct Queue {
    state: Mutex<QueueState>,
}

impl Queue {
    pub fn new() -> Self {
        Self::default()
    }

    /// Something is running or waiting to run.
    pub fn is_busy(&self) -> bool {
        self.lock().busy
    }

    /// Adds a batch at the end of the queue and starts the worker if it was idle. Returns the batch number.
    pub fn add(self: &Arc<Self>, tasks: Vec<Task>, options: RunOptions, emit: Emit) -> u64 {
        let mut state = self.lock();
        state.last_batch += 1;
        let batch = state.last_batch;
        emit(QueueEvent::Added {
            batch,
            dry_run: options.dry_run,
            tasks: tasks
                .iter()
                .map(|task| QueuedTask {
                    task_id: task.id.clone(),
                    label: task.label.clone(),
                    command: task.action.display(),
                })
                .collect(),
        });
        if tasks.is_empty() {
            emit(QueueEvent::BatchFinished { batch });
            return batch;
        }
        state.pending.extend(tasks.into_iter().map(|task| Queued {
            batch,
            options,
            task,
        }));
        if !state.busy {
            state.busy = true;
            let queue = Arc::clone(self);
            thread::spawn(move || queue.work(&emit));
        }
        batch
    }

    /// Takes a task that hasn't started out of the queue, with the tasks of its batch that need it.
    /// Returns `false` if it already started (or was never queued).
    pub fn cancel(&self, batch: u64, task_id: &str, emit: &Emit) -> bool {
        let mut state = self.lock();
        if !state
            .pending
            .iter()
            .any(|queued| queued.batch == batch && queued.task.id == task_id)
        {
            return false;
        }
        let mut removed: HashSet<String> = HashSet::from([task_id.to_owned()]);
        // Tasks come after what they need, so one pass in order catches chains too.
        for queued in state.pending.iter().filter(|queued| queued.batch == batch) {
            if queued
                .task
                .needs
                .as_ref()
                .is_some_and(|needed| removed.contains(needed))
            {
                removed.insert(queued.task.id.clone());
            }
        }
        state
            .pending
            .retain(|queued| queued.batch != batch || !removed.contains(&queued.task.id));
        let task_ids = removed.into_iter().collect();
        emit(QueueEvent::Cancelled { batch, task_ids });
        if state.current != Some(batch) && !state.has_pending(batch) {
            emit(QueueEvent::BatchFinished { batch });
        }
        true
    }

    fn work(&self, emit: &Emit) {
        let mut executor = Executor::new();
        loop {
            let next = {
                let mut state = self.lock();
                let next = state.pending.pop_front();
                match &next {
                    Some(queued) => state.current = Some(queued.batch),
                    None => {
                        state.busy = false;
                        state.current = None;
                    }
                }
                next
            };
            let Some(queued) = next else {
                emit(QueueEvent::Idle);
                return;
            };
            let batch = queued.batch;
            executor.select_batch(batch);
            executor.run_task(&queued.task, queued.options, &mut |event| {
                emit(tag(batch, event));
            });
            let mut state = self.lock();
            if !state.has_pending(batch) {
                state.current = None;
                // Emitted under the lock so a cancel can't announce the same batch.
                emit(QueueEvent::BatchFinished { batch });
            }
        }
    }

    /// A panic elsewhere must not stop the queue for good; the state stays consistent between calls.
    fn lock(&self) -> MutexGuard<'_, QueueState> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

fn tag(batch: u64, event: RunEvent) -> QueueEvent {
    match event {
        RunEvent::TaskStarted { task_id, command } => QueueEvent::TaskStarted {
            batch,
            task_id,
            command,
        },
        RunEvent::Output { task_id, line } => QueueEvent::Output {
            batch,
            task_id,
            line,
        },
        RunEvent::TaskFinished {
            task_id,
            status,
            exit_code,
        } => QueueEvent::TaskFinished {
            batch,
            task_id,
            status,
            exit_code,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIMULATE: RunOptions = RunOptions {
        dry_run: true,
        no_desktop_shortcuts: false,
    };
    use crate::exec::Cmd;
    use crate::pm::InstallAction;
    use crate::runner::TaskKind;
    use std::sync::mpsc;
    use std::time::Duration;

    fn task(id: &str, needs: Option<&str>) -> Task {
        Task {
            id: id.into(),
            label: id.to_uppercase(),
            action: InstallAction::Command(Cmd::new("true")),
            kind: TaskKind::Setup,
            needs: needs.map(Into::into),
        }
    }

    /// Collects events until the queue goes idle.
    fn recorder() -> (Emit, mpsc::Receiver<QueueEvent>) {
        let (tx, rx) = mpsc::channel();
        let tx = Mutex::new(tx);
        let emit: Emit = Arc::new(move |event| {
            let _ = tx.lock().unwrap().send(event);
        });
        (emit, rx)
    }

    fn until_idle(rx: &mpsc::Receiver<QueueEvent>) -> Vec<QueueEvent> {
        let mut events = Vec::new();
        loop {
            let event = rx
                .recv_timeout(Duration::from_secs(5))
                .expect("queue went idle");
            let idle = matches!(event, QueueEvent::Idle);
            events.push(event);
            if idle {
                return events;
            }
        }
    }

    fn finished(events: &[QueueEvent]) -> Vec<(u64, String)> {
        events
            .iter()
            .filter_map(|event| match event {
                QueueEvent::TaskFinished { batch, task_id, .. } => Some((*batch, task_id.clone())),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn batches_run_in_order_and_cancelled_tasks_take_their_dependents() {
        let queue = Arc::new(Queue::new());
        let (emit, rx) = recorder();
        // Pretend a worker is running so none starts; this thread does the work below.
        queue.lock().busy = true;
        let first = queue.add(
            vec![task("a", None), task("b", None)],
            SIMULATE,
            Arc::clone(&emit),
        );
        let second = queue.add(
            vec![
                task("update", None),
                task("install", Some("update")),
                task("other", None),
            ],
            SIMULATE,
            Arc::clone(&emit),
        );
        assert!(queue.cancel(second, "update", &emit));
        queue.work(&emit);
        let events: Vec<QueueEvent> = rx.try_iter().collect();
        assert!(!queue.is_busy());
        assert!(matches!(events.last(), Some(QueueEvent::Idle)));

        assert_eq!(
            finished(&events),
            [
                (first, "a".into()),
                (first, "b".into()),
                (second, "other".into())
            ]
        );
        let mut removed = events
            .iter()
            .find_map(|event| match event {
                QueueEvent::Cancelled { task_ids, .. } => Some(task_ids.clone()),
                _ => None,
            })
            .unwrap();
        removed.sort();
        assert_eq!(removed, ["install", "update"]);
        // Each batch finishes exactly once, the first before the second.
        let done: Vec<u64> = events
            .iter()
            .filter_map(|event| match event {
                QueueEvent::BatchFinished { batch } => Some(*batch),
                _ => None,
            })
            .collect();
        assert_eq!(done, [first, second]);
    }

    #[test]
    fn cancelling_a_whole_waiting_batch_finishes_it() {
        let queue = Arc::new(Queue::new());
        let (emit, rx) = recorder();
        queue.lock().busy = true;
        queue.add(vec![task("a", None)], SIMULATE, Arc::clone(&emit));
        let second = queue.add(vec![task("b", None)], SIMULATE, Arc::clone(&emit));
        assert!(queue.cancel(second, "b", &emit));
        let events: Vec<QueueEvent> = rx.try_iter().collect();
        assert!(
            matches!(events.last(), Some(QueueEvent::BatchFinished { batch }) if *batch == second)
        );
    }

    #[test]
    fn a_task_that_started_cant_be_cancelled_and_the_queue_restarts_after_idle() {
        let queue = Arc::new(Queue::new());
        let (emit, rx) = recorder();
        let batch = queue.add(vec![task("a", None)], SIMULATE, Arc::clone(&emit));
        until_idle(&rx);
        assert!(!queue.cancel(batch, "a", &emit));

        let again = queue.add(vec![task("a", None)], SIMULATE, Arc::clone(&emit));
        assert_eq!(finished(&until_idle(&rx)), [(again, "a".into())]);
    }

    #[test]
    fn an_empty_batch_finishes_at_once() {
        let queue = Arc::new(Queue::new());
        let (emit, rx) = recorder();
        let batch = queue.add(Vec::new(), SIMULATE, emit);
        assert!(!queue.is_busy());
        let events: Vec<QueueEvent> = rx.try_iter().collect();
        assert!(
            matches!(events.last(), Some(QueueEvent::BatchFinished { batch: b }) if *b == batch)
        );
    }
}
