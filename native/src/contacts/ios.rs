//! The address book through the Contacts framework.
use super::{Contact, ContactsAccess, Phone, answered};
use crate::uikit::{class, main};
use block2::RcBlock;
use objc2::msg_send;
use objc2::rc::{Allocated, Retained};
use objc2::runtime::{AnyObject, Bool};
use objc2_foundation::{NSArray, NSBundle, NSDictionary, NSError, NSString, NSURL};
use std::cell::RefCell;
use std::rc::Rc;

#[link(name = "Contacts", kind = "framework")]
unsafe extern "C" {
    static CNContactPhoneNumbersKey: &'static NSString;
    static CNLabelPhoneNumberMobile: &'static NSString;
    static CNLabelPhoneNumberiPhone: &'static NSString;
}

#[link(name = "UIKit", kind = "framework")]
unsafe extern "C" {
    static UIApplicationOpenSettingsURLString: &'static NSString;
}

// CNEntityTypeContacts and CNContactFormatterStyleFullName.
const CONTACTS: isize = 0;
const FULL_NAME: isize = 0;
// CNContactSortOrderGivenName.
const BY_NAME: isize = 2;

pub(super) fn access() -> ContactsAccess {
    let Some(store) = class(c"CNContactStore") else {
        return ContactsAccess::Blocked;
    };
    // SAFETY: a class method that takes the entity type.
    of(unsafe { msg_send![store, authorizationStatusForEntityType: CONTACTS] })
}

/// `CNAuthorizationStatus`; iOS never asks again once refused.
fn of(status: isize) -> ContactsAccess {
    match status {
        0 => ContactsAccess::NotAsked,
        3 => ContactsAccess::Granted,
        4 => ContactsAccess::Limited,
        _ => ContactsAccess::Blocked,
    }
}

fn store() -> Option<Retained<AnyObject>> {
    // SAFETY: CNContactStore's plain initializer.
    Some(unsafe { msg_send![class(c"CNContactStore")?, new] })
}

pub(super) fn request() -> Result<(), &'static str> {
    let why = NSString::from_str("NSContactsUsageDescription");
    if NSBundle::mainBundle()
        .objectForInfoDictionaryKey(&why)
        .is_none()
    {
        return Err("no NSContactsUsageDescription in Info.plist");
    }
    let store = store().ok_or("could not ask for contacts")?;
    let done = RcBlock::new(|_: Bool, _: *mut NSError| answered());
    // SAFETY: the store copies the block and calls it once: on a queue of its own after the
    // prompt, or here before it returns when the user has decided already.
    unsafe {
        let _: () = msg_send![&*store, requestAccessForEntityType: CONTACTS,
            completionHandler: &*done];
    }
    Ok(())
}

pub(super) fn read() -> Option<Vec<Contact>> {
    if !matches!(access(), ContactsAccess::Granted | ContactsAccess::Limited) {
        return None;
    }
    let formatter = class(c"CNContactFormatter")?;
    let request = class(c"CNContactFetchRequest")?;
    // SAFETY: each message goes to a live object of the class it names, with the types its header
    // declares, and only the keys asked for are read; the block runs before the call returns.
    unsafe {
        let name: Retained<AnyObject> =
            msg_send![formatter, descriptorForRequiredKeysForStyle: FULL_NAME];
        let phones: &AnyObject = CNContactPhoneNumbersKey;
        let keys = NSArray::from_slice(&[&*name, phones]);
        let request: Allocated<AnyObject> = msg_send![request, alloc];
        let request: Retained<AnyObject> = msg_send![request, initWithKeysToFetch: &*keys];
        let _: () = msg_send![&*request, setSortOrder: BY_NAME];
        let found = Rc::new(RefCell::new(Vec::new()));
        let into = Rc::clone(&found);
        let each = RcBlock::new(move |contact: *mut AnyObject, _: *mut Bool| {
            let phones = numbers(&*contact);
            if !phones.is_empty() {
                let name: Option<Retained<NSString>> =
                    msg_send![formatter, stringFromContact: contact, style: FULL_NAME];
                let name = name.map(|name| name.to_string()).unwrap_or_default();
                into.borrow_mut().push(Contact { name, phones });
            }
        });
        let read: bool = msg_send![&*store()?, enumerateContactsWithFetchRequest: &*request,
            error: std::ptr::null_mut::<*mut NSError>(), usingBlock: &*each];
        read.then(|| found.take())
    }
}

/// Each number of a CNContact once, as saved.
unsafe fn numbers(contact: &AnyObject) -> Vec<Phone> {
    let mut phones = Vec::new();
    // SAFETY: as in `read`; the numbers are CNLabeledValue over CNPhoneNumber.
    unsafe {
        let saved: Retained<NSArray> = msg_send![contact, phoneNumbers];
        for saved in saved.iter() {
            let label: Option<Retained<NSString>> = msg_send![&*saved, label];
            let number: Retained<AnyObject> = msg_send![&*saved, value];
            let number: Retained<NSString> = msg_send![&*number, stringValue];
            let phone = Phone {
                number: number.to_string(),
                // One saved without a label reads as a mobile, as the app's own list shows it.
                mobile: label.is_none_or(|label| {
                    *label == *CNLabelPhoneNumberMobile || *label == *CNLabelPhoneNumberiPhone
                }),
            };
            if !phone.number.trim().is_empty() && !phones.contains(&phone) {
                phones.push(phone);
            }
        }
    }
    phones
}

pub(super) fn settings() -> Result<(), &'static str> {
    main(|_| {
        // SAFETY: main thread; UIKit's own address for the app's page in Settings.
        unsafe {
            let app: Retained<AnyObject> = msg_send![class(c"UIApplication")?, sharedApplication];
            let page = NSURL::URLWithString(UIApplicationOpenSettingsURLString)?;
            let options = NSDictionary::<NSString, AnyObject>::new();
            let _: () = msg_send![&*app, openURL: &*page, options: &*options,
                completionHandler: std::ptr::null::<AnyObject>()];
            Some(())
        }
    })
    .unwrap_or(Some(()))
    .ok_or("could not open the settings")
}

// Run on a booted Simulator: `cargo test --target aarch64-apple-ios-sim --features contacts
// --no-run`, then `xcrun simctl spawn <udid> <test binary> contacts::ios`.
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_status_reads_as_what_the_app_can_do_about_it() {
        let all = [0, 1, 2, 3, 4].map(of);
        use ContactsAccess::{Blocked, Granted, Limited, NotAsked};
        assert_eq!(all, [NotAsked, Blocked, Blocked, Granted, Limited]);
        assert!(
            read().is_none() || access() == Granted,
            "no access, no contacts"
        );
        assert!(request().is_err(), "a test binary says nothing of why");
    }
}
