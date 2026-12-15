use super::*;
use birlinn::plugins::Registry;
#[cfg(any(
    feature = "network",
    feature = "notifications",
    not(target_arch = "wasm32")
))]
use birlinn::{Provider, plugins::Plugin};
#[cfg(any(feature = "secure-storage", feature = "notifications"))]
use std::sync::mpsc;

#[cfg(feature = "network")]
contract!(NetworkV1, "network", Network, rune::NetworkStatus);
#[cfg(feature = "network")]
pub enum Network {
    Read,
    /// Forward Cx::network_status or an App::on_network_change event.
    Update(rune::NetworkStatus),
}
#[cfg(feature = "network")]
struct Monitor(rune::NetworkStatus);
#[cfg(feature = "network")]
impl Provider<NetworkV1> for Monitor {
    fn handle(&mut self, change: Network) -> Result<rune::NetworkStatus, &'static str> {
        if let Network::Update(status) = change {
            self.0 = status;
        }
        Ok(self.0)
    }
}

#[cfg(feature = "secure-storage")]
pub enum Secret {
    Write {
        service: String,
        account: String,
        value: Vec<u8>,
    },
    Read {
        service: String,
        account: String,
    },
    Delete {
        service: String,
        account: String,
    },
}
#[cfg(feature = "secure-storage")]
pub type SecretResult =
    Result<Option<rune::credentials::Credential>, rune::credentials::CredentialError>;
#[cfg(feature = "secure-storage")]
contract!(
    SecureStorageV1,
    "secure-storage",
    Secret,
    mpsc::Receiver<SecretResult>
);
#[cfg(all(feature = "secure-storage", not(target_arch = "wasm32")))]
struct Vault(rune::Waker);
#[cfg(all(feature = "secure-storage", not(target_arch = "wasm32")))]
impl Provider<SecureStorageV1> for Vault {
    fn handle(&mut self, request: Secret) -> Result<mpsc::Receiver<SecretResult>, &'static str> {
        let (send, reply) = mpsc::channel();
        let wake = self.0.clone();
        std::thread::Builder::new()
            .name("credential-store".into())
            .spawn(move || {
                let store = rune::credentials::Credentials::system();
                let result = match request {
                    Secret::Write {
                        service,
                        account,
                        mut value,
                    } => {
                        let result = store.write_account(&service, &account, &value);
                        value.fill(0);
                        result.map(|_| None)
                    }
                    Secret::Read { service, account } => store.read_account(&service, &account),
                    Secret::Delete { service, account } => {
                        store.delete_account(&service, &account).map(|_| None)
                    }
                };
                if send.send(result).is_ok() {
                    wake()
                }
            })
            .map_err(|_| "could not start credential worker")?;
        Ok(reply)
    }
}

#[cfg(feature = "notifications")]
pub use rune_notify::{Identity, Notification, Permission};
#[cfg(feature = "notifications")]
pub struct Post {
    pub identity: Identity,
    pub message: Notification,
}
#[cfg(feature = "notifications")]
contract!(
    NotificationsV1,
    "notifications",
    Post,
    mpsc::Receiver<Result<(), Permission>>
);
#[cfg(feature = "notifications")]
struct Notifications(rune::Waker);
#[cfg(feature = "notifications")]
impl Provider<NotificationsV1> for Notifications {
    fn handle(
        &mut self,
        post: Post,
    ) -> Result<mpsc::Receiver<Result<(), Permission>>, &'static str> {
        rune_notify::register(&post.identity)
            .map_err(|_| "could not register notification identity")?;
        let (send, reply) = mpsc::channel();
        let wake = self.0.clone();
        rune_notify::request_permission(move |permission| {
            let result = if !permission.is_allowed() {
                Err(permission)
            } else if rune_notify::post(&post.message) {
                Ok(())
            } else {
                Err(Permission::Unavailable)
            };
            if send.send(result).is_ok() {
                wake()
            }
        });
        Ok(reply)
    }
}

pub(super) fn register(r: &mut Registry, wake: rune::Waker) {
    let _ = (&r, &wake);
    #[cfg(feature = "network")]
    r.register(Plugin::new::<NetworkV1, _>("rune", |_| {
        Ok(Monitor(rune::NetworkStatus::UNKNOWN))
    }));
    #[cfg(all(feature = "secure-storage", not(target_arch = "wasm32")))]
    {
        let w = wake.clone();
        r.register(Plugin::new::<SecureStorageV1, _>("system", move |_| {
            Ok(Vault(w.clone()))
        }));
    }
    #[cfg(feature = "notifications")]
    r.register(Plugin::new::<NotificationsV1, _>("rune", move |_| {
        Ok(Notifications(wake.clone()))
    }));
}

#[cfg(all(test, feature = "network"))]
mod tests {
    use super::*;
    #[test]
    fn offline_report_is_distinct_from_an_unknown_path() {
        let mut r = Registry::new();
        super::register(&mut r, std::sync::Arc::new(|| {}));
        let s = r.start().unwrap();
        let h = s.get::<NetworkV1>().unwrap();
        assert_eq!(h.call(Network::Read).unwrap(), rune::NetworkStatus::UNKNOWN);
        h.call(Network::Update(rune::NetworkStatus::OFFLINE))
            .unwrap();
        assert!(h.call(Network::Read).unwrap().is_offline());
    }
}
