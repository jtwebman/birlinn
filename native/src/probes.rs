//! Android activity callbacks hold a weak reference and never retain a closed app.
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
impl Provider<crate::CameraV1> for Device {
    fn handle(&mut self, _: ()) -> Result<(), &'static str> {
        self.request()
    }
}
#[cfg(feature = "location")]
struct PendingFix {
    request: crate::Location,
    reply: std::sync::mpsc::Sender<Option<crate::Coordinates>>,
}
#[cfg(feature = "location")]
static FIX: Mutex<Option<PendingFix>> = Mutex::new(None);

#[cfg(feature = "location")]
impl Provider<crate::LocationV1> for Device {
    fn handle(
        &mut self,
        request: crate::Location,
    ) -> Result<std::sync::mpsc::Receiver<Option<crate::Coordinates>>, &'static str> {
        let (reply, receive) = std::sync::mpsc::channel();
        {
            let mut slot = FIX.lock().unwrap();
            if slot.is_some() {
                return Err("a location request is pending");
            }
            *slot = Some(PendingFix { request, reply });
        }
        if let Err(e) = self.request() {
            FIX.lock().unwrap().take();
            return Err(e);
        }
        Ok(receive)
    }
}

#[cfg(feature = "location")]
#[unsafe(no_mangle)]
extern "system" fn Java_dev_birlinn_host_LocationProbe_wantsCoordinates(
    _: JNIEnv,
    _: JObject,
) -> jni::sys::jboolean {
    FIX.lock().is_ok_and(|s| {
        s.as_ref()
            .is_some_and(|f| matches!(f.request, crate::Location::Approximate))
    }) as _
}
#[cfg(feature = "location")]
#[unsafe(no_mangle)]
extern "system" fn Java_dev_birlinn_host_LocationProbe_deliver(
    _: JNIEnv,
    _: JObject,
    latitude: f64,
    longitude: f64,
) {
    if let Ok(mut slot) = FIX.lock()
        && let Some(f) = slot.take()
        && matches!(f.request, crate::Location::Approximate)
    {
        let _ = f.reply.send(Some(crate::Coordinates {
            latitude,
            longitude,
        }));
    }
}

#[cfg(feature = "biometrics")]
static BIOMETRICS: Mutex<Binding> = Mutex::new(Binding {
    probe: None,
    current: None,
    status: None,
});
#[cfg(feature = "biometrics")]
static MATCH: Mutex<Option<std::sync::mpsc::Sender<()>>> = Mutex::new(None);
#[cfg(feature = "biometrics")]
impl Provider<crate::BiometricsV1> for Device {
    fn handle(&mut self, _: ()) -> Result<std::sync::mpsc::Receiver<()>, &'static str> {
        let (send, receive) = std::sync::mpsc::channel();
        {
            let mut slot = MATCH.lock().unwrap();
            if slot.is_some() {
                return Err("authentication already pending");
            }
            *slot = Some(send);
        }
        if let Err(e) = self.request() {
            MATCH.lock().unwrap().take();
            return Err(e);
        }
        Ok(receive)
    }
}

pub fn register(registry: &mut Registry) {
    #[cfg(feature = "biometrics")]
    registry.register(Plugin::new::<crate::BiometricsV1, _>("android", |ctx| {
        Ok(Device::bind(&BIOMETRICS, ctx.status()))
    }));
    #[cfg(feature = "camera")]
    registry.register(Plugin::new::<crate::CameraV1, _>("android", |ctx| {
        Ok(Device::bind(&CAMERA, ctx.status()))
    }));
    #[cfg(feature = "location")]
    registry.register(Plugin::new::<crate::LocationV1, _>("android", |ctx| {
        Ok(Device::bind(&LOCATION, ctx.status()))
    }));
}

// Called by Probe.publish on the Android UI thread. Keep only a weak reference
// to the activity and cache its latest state if the app has not started yet.
#[unsafe(no_mangle)]
extern "system" fn Java_dev_birlinn_host_Probe_publish(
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
        #[cfg(feature = "biometrics")]
        3 => &BIOMETRICS,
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
        let _ = send.reply.send(None);
    }
    #[cfg(feature = "biometrics")]
    if id == 3
        && state != 4
        && let Some(sink) = MATCH.lock().unwrap().take()
        && state == 6
    {
        let _ = sink.send(());
    }
    let current = match state {
        0 | 6 => Availability::Ready,
        1 => Availability::PermissionRequired,
        2 => Availability::PermissionDenied,
        3 => Availability::MissingHardware,
        4 => Availability::Starting,
        7 => Availability::SetupRequired,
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
