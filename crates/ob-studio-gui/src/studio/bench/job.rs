//! A job of the Bench that runs on a thread of its own (the rate check, the search for the broken mod): what it has
//! done so far, and its result when it ends. The window polls it each frame and can cancel it.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use ob_studio::bisect::Step;

struct Shared<T> {
    steps: Vec<Step>,
    rate: u32,
    done: Option<T>,
}

/// What the job's thread reports through.
pub struct Hook<T> {
    shared: Arc<Mutex<Shared<T>>>,
    pub cancel: Arc<AtomicBool>,
    ctx: egui::Context,
}

impl<T> Hook<T> {
    pub fn step(&self, s: &Step) {
        if let Ok(mut g) = self.shared.lock() {
            g.steps.push(s.clone());
        }
        self.ctx.request_repaint();
    }

    pub fn rate(&self, fps: u32) {
        if let Ok(mut g) = self.shared.lock() {
            g.rate = fps;
        }
        self.ctx.request_repaint();
    }
}

pub struct Job<T> {
    shared: Arc<Mutex<Shared<T>>>,
    cancel: Arc<AtomicBool>,
}

impl<T: Send + 'static> Job<T> {
    pub fn start(ctx: &egui::Context, name: &str, work: impl FnOnce(&Hook<T>) -> T + Send + 'static) -> Result<Job<T>, String> {
        let shared = Arc::new(Mutex::new(Shared { steps: Vec::new(), rate: 0, done: None }));
        let cancel = Arc::new(AtomicBool::new(false));
        let hook = Hook { shared: shared.clone(), cancel: cancel.clone(), ctx: ctx.clone() };
        std::thread::Builder::new()
            .name(name.into())
            .spawn(move || {
                let out = work(&hook);
                if let Ok(mut g) = hook.shared.lock() {
                    g.done = Some(out);
                }
                hook.ctx.request_repaint();
            })
            .map_err(|e| e.to_string())?;
        Ok(Job { shared, cancel })
    }
}

impl<T> Job<T> {
    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::Relaxed);
    }

    pub fn cancelled(&self) -> bool {
        self.cancel.load(Ordering::Relaxed)
    }

    /// The steps so far and the rate being replayed (0: none yet).
    pub fn seen(&self) -> (Vec<Step>, u32) {
        self.shared.lock().map(|g| (g.steps.clone(), g.rate)).unwrap_or_default()
    }

    /// The result, once the thread has ended (taken once).
    pub fn take(&self) -> Option<T> {
        self.shared.lock().ok().and_then(|mut g| g.done.take())
    }
}
