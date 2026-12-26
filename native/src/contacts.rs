//! The address book: whether the app may read it, the system prompt that asks, the app's page in
//! the system settings, and the contacts with their phone numbers. Android and iOS; elsewhere
//! access reads as blocked and every call answers an error.
use std::sync::Mutex;

#[cfg(target_os = "ios")]
mod ios;

/// Where the app stands with contacts access.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ContactsAccess {
    /// Never asked: [`contacts_request`] shows the system prompt.
    NotAsked,
    /// Refused, and the system will still ask again.
    Denied,
    /// Refused for good, or not offered here: only the system settings can grant it now.
    Blocked,
    /// iOS 18 and later: the user shared some contacts, and [`contacts_load`] gives those. They
    /// choose more in the system settings.
    Limited,
    Granted,
}

/// A contact with at least one phone number, as saved, unformatted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Contact {
    pub name: String,
    pub phones: Vec<Phone>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Phone {
    pub number: String,
    /// Saved with a mobile label (mobile or work mobile).
    pub mobile: bool,
}

static WAKE: Mutex<Option<rune::Waker>> = Mutex::new(None);

/// Whether the app may read the contacts now. Android cannot tell "never asked" from "refused
/// for good" without asking, so the host remembers that it asked. It answers while the app is
/// paused too; before the app's activity is created it reads as [`ContactsAccess::Blocked`]. iOS
/// asks once, so a refusal there is `Blocked`.
#[must_use]
pub fn contacts_access() -> ContactsAccess {
    access()
}

/// Shows the system prompt for contacts access; `wake` runs once it is answered, when
/// [`contacts_access`] reads the answer. An error when no activity is shown, or on iOS without
/// `NSContactsUsageDescription` in Info.plist, where asking would end the app.
pub fn contacts_request(wake: &rune::Waker) -> Result<(), &'static str> {
    ask(wake, request)
}

fn ask(
    wake: &rune::Waker,
    request: impl FnOnce() -> Result<(), &'static str>,
) -> Result<(), &'static str> {
    let slot = || {
        WAKE.lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    };
    *slot() = Some(std::sync::Arc::clone(wake));
    // Not locked here: when the user has decided already, iOS answers within the call.
    let asked = request();
    if asked.is_err() {
        *slot() = None;
    }
    asked
}

/// Every contact with a phone number, in the address book's order by name. An error without access
/// or when the address book did not answer, so an empty list is an empty book.
pub fn contacts_load() -> Result<Vec<Contact>, &'static str> {
    read().ok_or("could not read the contacts")
}

/// [`contacts_load`] with an error read as no contacts.
#[must_use]
pub fn contacts_read() -> Vec<Contact> {
    contacts_load().unwrap_or_default()
}

/// Opens the app's page in the system settings, where a refused permission can be granted.
pub fn open_app_settings() -> Result<(), &'static str> {
    settings()
}

#[cfg(any(target_os = "android", test))]
fn parse(rows: &str) -> Vec<Contact> {
    let mut contacts: Vec<(String, Contact)> = Vec::new();
    for row in rows.split('\n') {
        let mut fields = row.split('\t');
        let (Some(id), Some(name), Some(number), Some(mobile)) =
            (fields.next(), fields.next(), fields.next(), fields.next())
        else {
            continue;
        };
        if number.trim().is_empty() {
            continue;
        }
        let phone = Phone {
            number: number.to_owned(),
            mobile: mobile == "1",
        };
        match contacts.iter_mut().find(|(had, _)| had == id) {
            Some((_, contact)) => {
                if !contact.phones.contains(&phone) {
                    contact.phones.push(phone);
                }
            }
            None => contacts.push((
                id.to_owned(),
                Contact {
                    name: name.to_owned(),
                    phones: vec![phone],
                },
            )),
        }
    }
    contacts.into_iter().map(|(_, contact)| contact).collect()
}

#[cfg(target_os = "android")]
fn access() -> ContactsAccess {
    match crate::host::call_string_paused("contactsAccess", "()Ljava/lang/String;", &[]).as_deref()
    {
        Some("granted") => ContactsAccess::Granted,
        Some("not_asked") => ContactsAccess::NotAsked,
        Some("denied") => ContactsAccess::Denied,
        _ => ContactsAccess::Blocked,
    }
}

#[cfg(target_os = "android")]
fn request() -> Result<(), &'static str> {
    if crate::host::call("requestContacts", "()Z", &[]) {
        Ok(())
    } else {
        Err("could not ask for contacts")
    }
}

#[cfg(target_os = "android")]
fn read() -> Option<Vec<Contact>> {
    crate::host::call_string_paused("readContacts", "()Ljava/lang/String;", &[])
        .map(|rows| parse(&rows))
}

#[cfg(target_os = "android")]
fn settings() -> Result<(), &'static str> {
    if crate::host::call("openAppSettings", "()Z", &[]) {
        Ok(())
    } else {
        Err("could not open the settings")
    }
}

#[cfg(target_os = "ios")]
use ios::{access, read, request, settings};

#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn access() -> ContactsAccess {
    ContactsAccess::Blocked
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn request() -> Result<(), &'static str> {
    Err("unsupported")
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn read() -> Option<Vec<Contact>> {
    None
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn settings() -> Result<(), &'static str> {
    Err("unsupported")
}

#[cfg(any(target_os = "android", target_os = "ios", test))]
fn answered() {
    let wake = WAKE
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .take();
    if let Some(wake) = wake {
        wake();
    }
}

#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
extern "system" fn Java_dev_birlinn_host_BirlinnActivity_contactsAnswered(
    _: jni::JNIEnv,
    _: jni::objects::JObject,
) {
    answered();
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};

    #[test]
    fn rows_group_by_contact_with_each_number_once() {
        let rows = "7\tAnn Lee\t(415) 555-0101\t1\n7\tAnn Lee\t415 555 0199\t0\n\
                    9\tBob\t+44 7911 123456\t0\n7\tAnn Lee\t(415) 555-0101\t1\n\
                    4\tNo number\t \t0\nbroken row\n";
        assert_eq!(
            parse(rows),
            [
                Contact {
                    name: "Ann Lee".into(),
                    phones: vec![
                        Phone {
                            number: "(415) 555-0101".into(),
                            mobile: true
                        },
                        Phone {
                            number: "415 555 0199".into(),
                            mobile: false
                        },
                    ],
                },
                Contact {
                    name: "Bob".into(),
                    phones: vec![Phone {
                        number: "+44 7911 123456".into(),
                        mobile: false
                    }],
                },
            ]
        );
        assert!(parse("").is_empty());
    }

    #[test]
    fn an_answer_wakes_the_app_once_and_a_failed_request_never() {
        let woken = Arc::new(AtomicUsize::new(0));
        let count = Arc::clone(&woken);
        let wake: rune::Waker = Arc::new(move || {
            count.fetch_add(1, Ordering::SeqCst);
        });
        assert!(contacts_request(&wake).is_err());
        assert_eq!(contacts_access(), ContactsAccess::Blocked);
        assert!(
            contacts_load().is_err(),
            "no address book is not an empty one"
        );
        assert!(contacts_read().is_empty());
        answered();
        assert_eq!(woken.load(Ordering::SeqCst), 0);
        let within_the_call = || {
            assert!(WAKE.try_lock().is_ok(), "locked, so the answer would hang");
            answered();
            Ok(())
        };
        assert_eq!(ask(&wake, within_the_call), Ok(()));
        assert_eq!(woken.load(Ordering::SeqCst), 1);
        answered();
        assert_eq!(woken.load(Ordering::SeqCst), 1);
    }
}
