//! Requests originating from the Device page. Only return status labels to the UI.
use super::*;
#[cfg(any(
    feature = "secure-storage",
    feature = "notifications",
    feature = "files",
    feature = "photos",
    feature = "sharing"
))]
use birlinn_native::*;

#[derive(Default)]
pub struct Requests {
    pub result: Option<&'static str>,
    pub auth: Option<std::sync::mpsc::Receiver<()>>,
    #[cfg(feature = "notifications")]
    pub notification: Option<std::sync::mpsc::Receiver<Result<(), Permission>>>,
    #[cfg(feature = "secure-storage")]
    vault: Option<(Phase, std::sync::mpsc::Receiver<SecretResult>)>,
}

#[cfg(feature = "secure-storage")]
enum Phase {
    Write,
    Read,
    Cleanup(bool),
}

impl State {
    pub fn poll_requests(&mut self) -> bool {
        use std::sync::mpsc::TryRecvError::Empty;
        let mut changed = false;
        if let Some(rx) = &self.requests.auth {
            let result = match rx.try_recv() {
                Ok(()) => Some("matched"),
                Err(Empty) => None,
                Err(_) => Some("incomplete"),
            };
            if let Some(result) = result {
                self.requests.auth = None;
                self.requests.result = Some(result);
                changed = true;
            }
        }
        #[cfg(feature = "notifications")]
        if let Some(rx) = &self.requests.notification {
            let result = match rx.try_recv() {
                Ok(Ok(())) => Some("posted"),
                Ok(Err(Permission::Denied)) => Some("denied"),
                Err(Empty) => None,
                _ => Some("unavailable"),
            };
            if let Some(result) = result {
                self.requests.notification = None;
                self.requests.result = Some(result);
                changed = true;
            }
        }
        #[cfg(feature = "secure-storage")]
        if let Some((phase, rx)) = self.requests.vault.take() {
            let answer = rx.try_recv();
            if matches!(answer, Err(Empty)) {
                self.requests.vault = Some((phase, rx));
            } else {
                changed = true;
                match phase {
                    Phase::Write if matches!(answer, Ok(Ok(_))) => self.vault(Phase::Read),
                    Phase::Write => self.requests.result = Some("unavailable"),
                    Phase::Read => self.vault(Phase::Cleanup(
                        matches!(answer,Ok(Ok(Some(ref c))) if c.secret()==b"sample"),
                    )),
                    Phase::Cleanup(matched) => {
                        self.requests.result = Some(if !matches!(answer, Ok(Ok(_))) {
                            "cleanup_error"
                        } else if matched {
                            "vault_ok"
                        } else {
                            "err"
                        })
                    }
                }
            }
        }
        changed
    }
    #[cfg(feature = "secure-storage")]
    pub fn test_vault(&mut self) {
        if self.requests.vault.is_none() {
            self.vault(Phase::Write)
        }
    }
    #[cfg(feature = "secure-storage")]
    fn vault(&mut self, phase: Phase) {
        let service = format!(
            "{}.vault-test",
            option_env!("BIRLINN_APP_ID").unwrap_or("dev.birlinn.lab.dev")
        );
        let account = "lab-sample".to_owned();
        let request = match phase {
            Phase::Write => Secret::Write {
                service,
                account,
                value: b"sample".to_vec(),
            },
            Phase::Read => Secret::Read { service, account },
            Phase::Cleanup(_) => Secret::Delete { service, account },
        };
        let rx = self
            .devices
            .get::<SecureStorageV1>()
            .and_then(|h| h.call(request).ok());
        if let Some(rx) = rx {
            self.requests.vault = Some((phase, rx));
            self.requests.result = Some("waiting");
        } else if matches!(phase, Phase::Read) {
            self.vault(Phase::Cleanup(false))
        } else {
            self.requests.result = Some(if matches!(phase, Phase::Write) {
                "unsupported"
            } else {
                "cleanup_error"
            })
        }
    }

    #[cfg(feature = "notifications")]
    pub fn post(&mut self) {
        if self.requests.notification.is_some() {
            return;
        }
        let request = Post {
            identity: Identity::new(
                option_env!("BIRLINN_APP_ID").unwrap_or("dev.birlinn.lab.dev"),
                "Birlinn Lab",
            ),
            message: Notification::new("sample", self.label("sample_text")),
        };
        self.requests.notification = self
            .devices
            .get::<NotificationsV1>()
            .and_then(|h| h.call(request).ok());
        self.requests.result = Some(if self.requests.notification.is_some() {
            "waiting"
        } else {
            "unavailable"
        });
    }
    #[cfg(any(feature = "photos", feature = "files"))]
    pub fn pick(&mut self, sheet: Option<Picker>, tx: &mut Tx) {
        let Some(sheet) = sheet else {
            self.requests.result = Some("unsupported");
            return;
        };
        self.requests.result = Some("waiting");
        sheet.show(tx, |s: &mut State, result, _| {
            s.requests.result = Some(match result {
                Ok(Some(_)) => "picked",
                Ok(None) => "incomplete",
                Err(_) => "unavailable",
            });
        });
    }
    #[cfg(feature = "sharing")]
    pub fn share(&mut self, tx: &mut Tx) {
        let sheet = self
            .devices
            .get::<SharingV1>()
            .and_then(|h| h.call(self.label("sample_text").to_owned()).ok());
        self.requests.result = Some("sheet");
        if sheet
            .and_then(|sheet| {
                sheet
                    .show(tx, "share_sample", |s: &mut State, result, _| {
                        s.requests.result = Some(match result {
                            Ok(Some(_)) => "shared",
                            Ok(None) => "incomplete",
                            Err(_) => "unavailable",
                        });
                    })
                    .ok()
            })
            .is_none()
        {
            self.requests.result = Some("unsupported")
        }
    }
}
