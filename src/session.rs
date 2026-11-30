use std::{
    io,
    sync::{Arc, Mutex, mpsc},
};

use iced::{
    Executor,
    futures::{
        self,
        channel::oneshot,
        executor::{ThreadPool, ThreadPoolBuilder},
    },
};

use crate::storage::Preferences;

pub struct UiExecutor(ThreadPool);

impl Executor for UiExecutor {
    fn new() -> io::Result<Self> {
        ThreadPoolBuilder::new()
            .pool_size(1)
            .name_prefix("fm-ui-")
            .create()
            .map(Self)
    }

    fn spawn(&self, future: impl Future<Output = ()> + Send + 'static) {
        self.0.spawn_ok(future);
    }

    fn block_on<T>(&self, future: impl Future<Output = T>) -> T {
        futures::executor::block_on(future)
    }
}

#[derive(Default)]
struct WriteState {
    pending: Option<Preferences>,
    waiters: Vec<oneshot::Sender<()>>,
    error: Option<String>,
}

#[derive(Default)]
pub struct PreferenceWriter {
    wake: Option<mpsc::SyncSender<()>>,
    state: Arc<Mutex<WriteState>>,
}

impl PreferenceWriter {
    pub fn queue(&mut self, prefs: Preferences) -> io::Result<Option<String>> {
        if self.wake.is_none() {
            let (sender, receiver) = mpsc::sync_channel(1);
            let state = self.state.clone();
            std::thread::Builder::new()
                .name("fm-preferences".into())
                .spawn(move || {
                    while receiver.recv().is_ok() {
                        loop {
                            let next = {
                                let mut state = state.lock().expect("preference writer state");
                                if state.pending.is_none() {
                                    for waiter in state.waiters.drain(..) {
                                        let _ = waiter.send(());
                                    }
                                }
                                state.pending.take()
                            };
                            let Some(prefs) = next else { break };
                            if let Err(error) = prefs.save() {
                                state.lock().expect("preference writer state").error =
                                    Some(error.to_string());
                            }
                        }
                    }
                })?;
            self.wake = Some(sender);
        }
        let mut state = self.state.lock().expect("preference writer state");
        state.pending = Some(prefs);
        let error = state.error.take();
        drop(state);
        self.wake()?;
        Ok(error)
    }

    pub fn flush(&self) -> oneshot::Receiver<()> {
        let (sender, receiver) = oneshot::channel();
        if self.wake.is_none() {
            let _ = sender.send(());
        } else {
            self.state
                .lock()
                .expect("preference writer state")
                .waiters
                .push(sender);
            if self.wake().is_err() {
                for waiter in self
                    .state
                    .lock()
                    .expect("preference writer state")
                    .waiters
                    .drain(..)
                {
                    let _ = waiter.send(());
                }
            }
        }
        receiver
    }

    fn wake(&self) -> io::Result<()> {
        match self.wake.as_ref().map(|sender| sender.try_send(())) {
            Some(Err(mpsc::TrySendError::Disconnected(_))) => {
                Err(io::Error::other("Preference writer stopped"))
            }
            _ => Ok(()),
        }
    }
}
