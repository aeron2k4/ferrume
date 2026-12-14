use super::{InstanceConfig, load_application};
use ferrume_core::EventQueue;
use ferrume_jvm::interpreter::Vm;
use ferrume_midp::{MidletManager, lcdui::DisplayHandle};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

pub(super) enum Action {
    Pause,
    Resume,
    Stop,
}

pub(super) struct Worker {
    actions: Sender<Action>,
    ready: Receiver<()>,
    handle: JoinHandle<Result<(), String>>,
}

impl Worker {
    pub(super) fn spawn(id: usize, config: InstanceConfig) -> Result<Self, String> {
        let (actions, requests) = mpsc::channel();
        let (ack, ready) = mpsc::channel();
        let handle = thread::Builder::new()
            .name(format!("ferrume-{id}"))
            .spawn(move || run(config, requests, ack))
            .map_err(|e| e.to_string())?;
        Ok(Self {
            actions,
            ready,
            handle,
        })
    }

    pub(super) fn send(&self, action: Action) {
        // A disconnected worker returns its original error through join.
        let _ = self.actions.send(action);
    }

    pub(super) fn acknowledged(&self) -> bool {
        self.ready.recv().is_ok()
    }
    pub(super) fn finished(&self) -> bool {
        self.handle.is_finished()
    }
    pub(super) fn join(self) -> Result<(), String> {
        self.handle
            .join()
            .map_err(|_| "instance worker panicked".to_owned())?
    }
}

fn run(config: InstanceConfig, requests: Receiver<Action>, ack: Sender<()>) -> Result<(), String> {
    let (mut loader, descriptor) = load_application(&config.path, config.class.as_deref())?;
    let mixer = ferrume_audio::AudioMixer::new();
    let mut vm = Vm::new(&mut loader);
    // Keep lifecycle acknowledgements, display pumping and worker joins bounded.
    vm.set_execution_timeout(Duration::from_secs(1));
    vm.set_audio_mixer(mixer.handle());
    ferrume_midp::register_audio_natives(&mut vm);
    let mut midlet = MidletManager::new(descriptor);
    midlet.start(&mut vm).map_err(|e| e.to_string())?;
    let result = drive(&mut vm, &mut midlet, requests, ack);
    vm.resume();
    let cleanup = midlet.destroy(&mut vm, true).map_err(|e| e.to_string());
    result.and(cleanup)
}

fn drive(
    vm: &mut Vm<'_>,
    midlet: &mut MidletManager,
    requests: Receiver<Action>,
    ack: Sender<()>,
) -> Result<(), String> {
    let display = DisplayHandle::from_vm(vm).ok_or("MIDlet display was not installed")?;
    let mut events = EventQueue::new(256);
    let mut previous = Instant::now();
    let mut paused = false;
    let mut changed = true;
    loop {
        if !paused {
            // Keep fractional milliseconds for the next slice.
            let millis = previous.elapsed().as_millis() as u64;
            vm.advance_virtual_time(millis);
            previous += Duration::from_millis(millis);
            vm.run_scheduler_slice(8).map_err(|e| e.to_string())?;
            display.pump(vm, &mut events).map_err(|e| e.to_string())?;
        }
        if changed && ack.send(()).is_err() {
            break;
        }
        changed = false;
        let action = if paused {
            requests.recv().unwrap_or(Action::Stop)
        } else {
            match requests.recv_timeout(Duration::from_millis(16)) {
                Ok(action) => action,
                Err(RecvTimeoutError::Timeout) => continue,
                Err(RecvTimeoutError::Disconnected) => break,
            }
        };
        match action {
            Action::Pause => {
                midlet.pause(vm).map_err(|e| e.to_string())?;
                vm.pause();
                paused = true;
            }
            Action::Resume => {
                vm.resume();
                previous = Instant::now();
                midlet.start(vm).map_err(|e| e.to_string())?;
                paused = false;
            }
            Action::Stop => break,
        }
        changed = true;
    }
    Ok(())
}
