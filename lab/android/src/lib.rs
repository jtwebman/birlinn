//! Public Birlinn providers for the Lab's single Android activity.
#![cfg(all(target_os = "android", any(feature = "camera", feature = "location")))]

use birlinn::{
    Provider,
    plugins::{Availability, Plugin, Registry, Status},
};
use jni::{
    JNIEnv, JavaVM,
    objects::{JObject, WeakRef},
    sys::jint,
};
use std::sync::{Mutex, OnceLock};

static VM: OnceLock<JavaVM> = OnceLock::new();

#[derive(Default)]
struct Binding {
    probe: Option<WeakRef>,
    current: Option<Availability>,
    status: Option<Status>,
}

struct Device(&'static Mutex<Binding>);
impl Device {
    fn bind(slot: &'static Mutex<Binding>, status: Status) -> Self {
        let mut binding = slot.lock().unwrap();
        status.set(binding.current.unwrap_or(Availability::Starting));
        binding.status = Some(status);
        Self(slot)
    }

    fn request(&self) -> Result<(), &'static str> {
        let vm = VM.get().ok_or("No Java VM")?;
        let mut env = vm.attach_current_thread().map_err(|_| "Could not attach")?;
        let (probe, status) = {
            let binding = self.0.lock().unwrap();
            let probe = binding
                .probe
                .as_ref()
                .ok_or("No activity")?
                .upgrade_local(&env)
                .map_err(|_| "Probe unavailable")?
                .ok_or("Activity closed")?;
            (probe, binding.status.clone().ok_or("Provider closed")?)
        };
        let probe = env.auto_local(probe);
        status.set(Availability::Starting);
        // Java can publish a result synchronously. Never hold the binding across this call.
        if env.call_method(&probe, "begin", "()V", &[]).is_err() {
            let _ = env.exception_clear();
            status.set(Availability::TemporarilyUnavailable);
            return Err("Could not start device check");
        }
        Ok(())
    }
}

#[cfg(feature = "camera")]
static CAMERA: Mutex<Binding> = Mutex::new(Binding {
    probe: None,
    current: None,
    status: None,
});
#[cfg(feature = "location")]
static LOCATION: Mutex<Binding> = Mutex::new(Binding {
    probe: None,
    current: None,
    status: None,
});

#[cfg(feature = "camera")]
impl Provider<lab_contracts::CameraV1> for Device {
    fn handle(&mut self, _: ()) -> Result<(), &'static str> {
        self.request()
    }
}
#[cfg(feature = "location")]
static FIX: Mutex<Option<std::sync::mpsc::Sender<()>>> = Mutex::new(None);

#[cfg(feature = "location")]
impl Provider<lab_contracts::LocationV1> for Device {
    fn handle(&mut self, _: ()) -> Result<std::sync::mpsc::Receiver<()>, &'static str> {
        let (send, receive) = std::sync::mpsc::channel();
        *FIX.lock().unwrap() = Some(send);
        self.request()?;
        Ok(receive)
    }
}

pub fn register(registry: &mut Registry) {
    #[cfg(feature = "camera")]
    registry.register(Plugin::new::<lab_contracts::CameraV1, _>(
        "android",
        |ctx| Ok(Device::bind(&CAMERA, ctx.status())),
    ));
    #[cfg(feature = "location")]
    registry.register(Plugin::new::<lab_contracts::LocationV1, _>(
        "android",
        |ctx| Ok(Device::bind(&LOCATION, ctx.status())),
    ));
}

// Called by Probe.publish on the Android UI thread. Keep only a weak reference
// to the activity and cache its latest state if the app has not started yet.
#[unsafe(no_mangle)]
extern "system" fn Java_dev_birlinn_lab_Probe_publish(
    env: JNIEnv,
    host: JObject,
    id: jint,
    state: jint,
) {
    let slot = match id {
        #[cfg(feature = "camera")]
        1 => &CAMERA,
        #[cfg(feature = "location")]
        2 => &LOCATION,
        _ => return,
    };
    if let Ok(vm) = env.get_java_vm() {
        let _ = VM.set(vm);
    }
    let Ok(probe) = env.new_weak_ref(host) else {
        return;
    };
    #[cfg(feature = "location")]
    if id == 2
        && state != 4
        && let Ok(mut sink) = FIX.lock()
        && let Some(send) = sink.take()
        && state == 6
    {
        let _ = send.send(());
    }
    let current = match state {
        0 | 6 => Availability::Ready,
        1 => Availability::PermissionRequired,
        2 => Availability::PermissionDenied,
        3 => Availability::MissingHardware,
        4 => Availability::Starting,
        _ => Availability::TemporarilyUnavailable,
    };
    let Ok(mut binding) = slot.lock() else {
        return;
    };
    binding.current = Some(current);
    binding.probe = probe;
    if let Some(status) = &binding.status {
        status.set(current);
    }
}
