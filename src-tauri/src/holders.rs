//! Finds the other apps Alan must not share the keyboard with (macOS).
//!
//! Two sources, because the keyboard is not always plugged in:
//!
//! * Every client of an IOHIDDevice shows up in the IORegistry with an
//!   `IOUserClientCreator` property of the form "pid 1234, ProcessName". That
//!   catches any app that has the board open right now, whatever it is called.
//! * ReAI's keyboard apps have bundle identifiers under `com.reai.board-`. One
//!   that is merely running would claim the board the moment it is plugged in,
//!   so Alan stays off before that can happen.
//!
//! Either way the window shows a clear message instead of a failed connection.
//! What Alan does about them — step aside, or keep the board — is decided by
//! who was open first; see `board::BoardService`.

/// Another app that wants the keyboard.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KeyboardApp {
    pub pid: i32,
    /// The name a person recognizes.
    pub name: String,
}

/// The app bundle at `path`: its identifier (`None` for one without), and the
/// name a person knows it by. `None` when there is no app there.
#[cfg(target_os = "macos")]
pub(crate) fn bundle(path: &str) -> Option<(Option<String>, String)> {
    imp::bundle(path)
}

/// Keyboard apps that are open right now, by process: ReAI's own and
/// anything that has the board's HID device open.
#[cfg(not(target_os = "macos"))]
pub fn keyboard_apps() -> Vec<KeyboardApp> {
    Vec::new()
}

#[cfg(target_os = "macos")]
pub fn keyboard_apps() -> Vec<KeyboardApp> {
    imp::keyboard_apps()
}

#[cfg(target_os = "macos")]
mod imp {
    use core::ffi::c_void;
    use std::collections::BTreeMap;
    use std::ffi::{c_char, c_int, CStr, CString};
    use std::sync::Mutex;

    use super::KeyboardApp;

    type IoObject = u32;
    type IoIterator = u32;
    type KernReturn = c_int;
    type IoOptionBits = u32;
    type Boolean = u8;

    type CfType = *const c_void;
    type CfString = *const c_void;
    type CfMutableDictionary = *mut c_void;
    type CfAllocator = *const c_void;
    type CfIndex = isize;
    type CfStringEncoding = u32;
    type CfNumberType = CfIndex;
    type CfNumber = *const c_void;

    /// ReAI Vibe Board: vendor 0x363C, product 0xED20.
    const VENDOR_ID: i32 = 0x363C;
    const PRODUCT_ID: i32 = 0xED20;

    /// Bundle identifiers of the ReAI keyboard apps (Board Light, Board, V3).
    const KEYBOARD_APP_ID_PREFIX: &str = "com.reai.board-";

    const KERN_SUCCESS: KernReturn = 0;
    const UTF8: CfStringEncoding = 0x0800_0100;
    const SINT32: CfNumberType = 3;
    const CHILD_PLANE: &[u8] = b"IOChildPlane\0";
    const PROC_ALL_PIDS: u32 = 1;

    #[link(name = "CoreFoundation", kind = "framework")]
    extern "C" {
        static kCFAllocatorDefault: CfAllocator;
        fn CFStringCreateWithCString(
            allocator: CfAllocator,
            c_str: *const c_char,
            encoding: CfStringEncoding,
        ) -> CfString;
        fn CFStringGetCString(
            string: CfString,
            buffer: *mut c_char,
            buffer_size: CfIndex,
            encoding: CfStringEncoding,
        ) -> Boolean;
        fn CFGetTypeID(cf: CfType) -> usize;
        fn CFStringGetTypeID() -> usize;
        fn CFDictionarySetValue(dict: CfMutableDictionary, key: CfType, value: CfType);
        fn CFNumberCreate(
            allocator: CfAllocator,
            number_type: CfNumberType,
            value_ptr: *const c_void,
        ) -> CfNumber;
        fn CFRelease(cf: CfType);
        fn CFURLCreateFromFileSystemRepresentation(
            allocator: CfAllocator,
            buffer: *const u8,
            buffer_len: CfIndex,
            is_directory: Boolean,
        ) -> CfType;
        fn CFBundleCreate(allocator: CfAllocator, bundle_url: CfType) -> CfType;
        fn CFBundleGetIdentifier(bundle: CfType) -> CfString;
        /// (The answer can be anything; an app's name is a `CFStringRef`.)
        fn CFBundleGetValueForInfoDictionaryKey(bundle: CfType, key: CfString) -> CfType;
    }

    #[link(name = "IOKit", kind = "framework")]
    extern "C" {
        fn IOServiceGetMatchingServices(
            port: u32,
            matching: CfMutableDictionary,
            existing: *mut IoIterator,
        ) -> KernReturn;
        fn IOServiceMatching(name: *const c_char) -> CfMutableDictionary;
        fn IOIteratorNext(iterator: IoIterator) -> IoObject;
        fn IOObjectRelease(object: IoObject) -> KernReturn;
        fn IORegistryEntryCreateIterator(
            entry: IoObject,
            plane: *const c_char,
            options: IoOptionBits,
            iterator: *mut IoIterator,
        ) -> KernReturn;
        fn IORegistryEntryCreateCFProperty(
            entry: IoObject,
            key: CfString,
            allocator: CfAllocator,
            options: IoOptionBits,
        ) -> CfType;
    }

    // Part of libSystem; `name = "libproc"` would make the linker look for
    // "liblibproc".
    #[link(name = "proc", kind = "dylib")]
    extern "C" {
        fn proc_listpids(
            kind: u32,
            typeinfo: u32,
            buffer: *mut c_void,
            buffer_size: c_int,
        ) -> c_int;
        fn proc_pidpath(pid: c_int, buffer: *mut c_char, buffersize: u32) -> c_int;
    }

    /// A retained CoreFoundation object.
    struct OwnedCf(CfType);

    impl Drop for OwnedCf {
        fn drop(&mut self) {
            unsafe { CFRelease(self.0) }
        }
    }

    fn cf_string(text: &str) -> CfString {
        let text = CString::new(text).expect("CoreFoundation key contains a NUL byte");
        unsafe { CFStringCreateWithCString(kCFAllocatorDefault, text.as_ptr(), UTF8) }
    }

    fn cf_to_string(string: CfString) -> Option<String> {
        if string.is_null() || unsafe { CFGetTypeID(string) } != unsafe { CFStringGetTypeID() } {
            return None;
        }
        let mut buffer = [0 as c_char; 1024];
        let ok = unsafe { CFStringGetCString(string, buffer.as_mut_ptr(), buffer.len() as CfIndex, UTF8) };
        if ok == 0 {
            return None;
        }
        Some(unsafe { CStr::from_ptr(buffer.as_ptr()) }.to_string_lossy().into_owned())
    }

    /// Yields retained objects from an IOKit iterator and releases it when done.
    struct IoIter(IoIterator);

    impl Iterator for IoIter {
        type Item = IoObject;

        fn next(&mut self) -> Option<IoObject> {
            let object = unsafe { IOIteratorNext(self.0) };
            (object != 0).then_some(object)
        }
    }

    impl Drop for IoIter {
        fn drop(&mut self) {
            unsafe { IOObjectRelease(self.0) };
        }
    }

    /// Every keyboard app open right now, one entry per process, by pid.
    pub fn keyboard_apps() -> Vec<KeyboardApp> {
        let mut apps: BTreeMap<i32, String> = device_holders().into_iter().collect();
        for (pid, name) in running_keyboard_apps() {
            apps.entry(pid).or_insert(name);
        }
        apps.into_iter()
            .map(|(pid, name)| KeyboardApp { pid, name })
            .collect()
    }

    /// Apps that have the board's HID device open right now, as (pid, name).
    fn device_holders() -> Vec<(i32, String)> {
        let mut clients: BTreeMap<i32, String> = BTreeMap::new();
        unsafe {
            let matching = IOServiceMatching(b"IOHIDDevice\0".as_ptr().cast());
            if matching.is_null() {
                return Vec::new();
            }
            let vendor_key = OwnedCf(cf_string("VendorID"));
            let product_key = OwnedCf(cf_string("ProductID"));
            let vendor = OwnedCf(CFNumberCreate(
                kCFAllocatorDefault,
                SINT32,
                (&VENDOR_ID as *const i32).cast(),
            ));
            let product = OwnedCf(CFNumberCreate(
                kCFAllocatorDefault,
                SINT32,
                (&PRODUCT_ID as *const i32).cast(),
            ));
            CFDictionarySetValue(matching, vendor_key.0, vendor.0);
            CFDictionarySetValue(matching, product_key.0, product.0);

            let mut devices: IoIterator = 0;
            // Port 0 is MACH_PORT_NULL, i.e. the default. On success the call
            // takes ownership of `matching`.
            if IOServiceGetMatchingServices(0, matching, &mut devices) != KERN_SUCCESS {
                CFRelease(matching);
                return Vec::new();
            }
            let creator_key = OwnedCf(cf_string("IOUserClientCreator"));
            for device in IoIter(devices) {
                collect_clients(device, creator_key.0, &mut clients);
            }
        }
        clients
            .into_iter()
            .filter(|(pid, _)| is_other_app(*pid))
            .map(|(pid, name)| (pid, display_name(pid, name)))
            .collect()
    }

    /// Walks `root` and everything below it in the child plane, recording each
    /// user client's creator. Takes ownership of `root`.
    unsafe fn collect_clients(root: IoObject, key: CfString, clients: &mut BTreeMap<i32, String>) {
        let mut stack = vec![root];
        while let Some(node) = stack.pop() {
            let mut children: IoIterator = 0;
            if IORegistryEntryCreateIterator(node, CHILD_PLANE.as_ptr().cast(), 0, &mut children)
                == KERN_SUCCESS
            {
                for child in IoIter(children) {
                    if let Some((pid, name)) = creator(child, key) {
                        clients.entry(pid).or_insert(name);
                    }
                    stack.push(child);
                }
            }
            IOObjectRelease(node);
        }
    }

    /// `IOUserClientCreator` of one object, as ("pid", process name).
    unsafe fn creator(node: IoObject, key: CfString) -> Option<(i32, String)> {
        let value = IORegistryEntryCreateCFProperty(node, key, kCFAllocatorDefault, 0);
        if value.is_null() {
            return None;
        }
        let value = OwnedCf(value);
        let text = cf_to_string(value.0)?;
        parse_creator(&text)
    }

    /// `"pid 1234, Some App"` → `(1234, "Some App")`.
    fn parse_creator(text: &str) -> Option<(i32, String)> {
        let rest = text.strip_prefix("pid ")?;
        let (pid, name) = rest.split_once(", ")?;
        Some((pid.parse().ok()?, name.trim().to_string()))
    }

    /// ReAI keyboard apps that are running, whether or not a board is plugged
    /// in: the other half of "two keyboard apps are never open at once".
    fn running_keyboard_apps() -> Vec<(i32, String)> {
        all_pids()
            .into_iter()
            .filter(|&pid| pid as u32 != std::process::id())
            .filter_map(|pid| {
                let path = executable_path(pid);
                let bundle = app_bundle(&path)?;
                let id = bundle_identifier(bundle)?;
                is_keyboard_app(&id).then(|| (pid, app_name(bundle).to_string()))
            })
            .collect()
    }

    fn is_keyboard_app(bundle_id: &str) -> bool {
        bundle_id.starts_with(KEYBOARD_APP_ID_PREFIX)
    }

    fn all_pids() -> Vec<i32> {
        // Processes can start between the size query and the read; the extra
        // room makes a short read unlikely, and a missed one is caught next tick.
        let needed = unsafe { proc_listpids(PROC_ALL_PIDS, 0, std::ptr::null_mut(), 0) };
        if needed <= 0 {
            return Vec::new();
        }
        let mut buffer = vec![0 as i32; needed as usize / 4 + 64];
        let written = unsafe {
            proc_listpids(
                PROC_ALL_PIDS,
                0,
                buffer.as_mut_ptr().cast(),
                (buffer.len() * 4) as c_int,
            )
        };
        if written <= 0 {
            return Vec::new();
        }
        buffer.truncate(written as usize / 4);
        buffer.retain(|&pid| pid > 0);
        buffer
    }

    fn executable_path(pid: i32) -> String {
        let mut buffer = [0 as c_char; 4096];
        let length = unsafe { proc_pidpath(pid, buffer.as_mut_ptr(), buffer.len() as u32) };
        if length <= 0 {
            return String::new();
        }
        unsafe { CStr::from_ptr(buffer.as_ptr()) }
            .to_string_lossy()
            .into_owned()
    }

    /// `…/Some App.app/Contents/MacOS/tool` → `…/Some App.app`.
    fn app_bundle(executable: &str) -> Option<&str> {
        let end = executable.find(".app/Contents/MacOS/")?;
        Some(&executable[..end + ".app".len()])
    }

    fn app_name(bundle: &str) -> &str {
        let name = bundle.rsplit('/').next().unwrap_or(bundle);
        name.strip_suffix(".app").unwrap_or(name)
    }

    /// Bundle identifiers by app path, so each app's Info.plist is read once.
    /// `None` is cached too: paths without a readable bundle never match.
    static BUNDLE_IDS: Mutex<BTreeMap<String, Option<String>>> = Mutex::new(BTreeMap::new());

    fn bundle_identifier(bundle: &str) -> Option<String> {
        let mut cache = BUNDLE_IDS.lock().unwrap();
        if let Some(id) = cache.get(bundle) {
            return id.clone();
        }
        let id = read_bundle_identifier(bundle);
        if cache.len() >= 256 {
            cache.clear();
        }
        cache.insert(bundle.to_string(), id.clone());
        id
    }

    /// The app bundle at `path`: its identifier (`None` for one without), and
    /// the name a person knows it by. `None` when there is no app there.
    pub fn bundle(path: &str) -> Option<(Option<String>, String)> {
        if !path.ends_with(".app") {
            return None;
        }
        let path = CString::new(path).ok()?;
        unsafe {
            let url = OwnedCf(CFURLCreateFromFileSystemRepresentation(
                kCFAllocatorDefault,
                path.as_ptr().cast(),
                path.as_bytes().len() as CfIndex,
                1,
            ));
            if url.0.is_null() {
                return None;
            }
            let opened = OwnedCf(CFBundleCreate(kCFAllocatorDefault, url.0));
            if opened.0.is_null() {
                return None;
            }
            // Borrowed from the bundle: copied out before the bundle is released.
            let identifier = cf_to_string(CFBundleGetIdentifier(opened.0));
            let name = ["CFBundleDisplayName", "CFBundleName"].into_iter().find_map(|key| {
                let key = OwnedCf(cf_string(key));
                cf_to_string(CFBundleGetValueForInfoDictionaryKey(opened.0, key.0))
            });
            Some((identifier, name.unwrap_or_else(|| app_name(path.to_str().unwrap_or("")).to_string())))
        }
    }

    fn read_bundle_identifier(bundle: &str) -> Option<String> {
        let path = CString::new(bundle).ok()?;
        unsafe {
            let url = OwnedCf(CFURLCreateFromFileSystemRepresentation(
                kCFAllocatorDefault,
                path.as_ptr().cast(),
                bundle.len() as CfIndex,
                1,
            ));
            if url.0.is_null() {
                return None;
            }
            let opened = OwnedCf(CFBundleCreate(kCFAllocatorDefault, url.0));
            if opened.0.is_null() {
                return None;
            }
            // Borrowed from the bundle: copy it out before the bundle is released.
            cf_to_string(CFBundleGetIdentifier(opened.0))
        }
    }

    /// Is this a user-facing app other than Alan itself? System daemons
    /// (WindowServer and friends) see every HID device and are not conflicts.
    /// When in doubt, say no: a false conflict would block the app for nothing.
    fn is_other_app(pid: i32) -> bool {
        if pid <= 0 || pid as u32 == std::process::id() {
            return false;
        }
        let path = executable_path(pid);
        if path.is_empty() {
            return false;
        }
        const SYSTEM_PREFIXES: &[&str] = &["/System/", "/usr/", "/Library/Apple/", "/bin/", "/sbin/"];
        !SYSTEM_PREFIXES.iter().any(|prefix| path.starts_with(prefix))
    }

    /// The name a person recognizes: the app bundle's name when there is one.
    fn display_name(pid: i32, process_name: String) -> String {
        let path = executable_path(pid);
        if let Some(bundle) = app_bundle(&path) {
            return app_name(bundle).to_string();
        }
        if process_name.is_empty() {
            format!("pid {pid}")
        } else {
            process_name
        }
    }

    #[cfg(test)]
    mod tests {
        use super::{
            all_pids, app_bundle, app_name, is_keyboard_app, is_other_app, keyboard_apps,
            parse_creator,
        };

        #[test]
        fn parses_the_creator_property() {
            assert_eq!(
                parse_creator("pid 70804, audioanalyticsd"),
                Some((70804, "audioanalyticsd".to_string()))
            );
        }

        #[test]
        fn rejects_other_shapes() {
            assert_eq!(parse_creator("something else"), None);
            assert_eq!(parse_creator("pid x, Name"), None);
        }

        #[test]
        fn finds_the_bundle_of_an_executable() {
            let path = "/Applications/ReAI Board Light.app/Contents/MacOS/reai-board-light";
            assert_eq!(app_bundle(path), Some("/Applications/ReAI Board Light.app"));
            assert_eq!(app_name("/Applications/ReAI Board Light.app"), "ReAI Board Light");
            assert_eq!(app_bundle("/usr/libexec/logd"), None);
        }

        #[test]
        fn knows_an_app_by_its_identifier_and_its_name() {
            let (identifier, name) = super::super::bundle("/System/Library/CoreServices/Finder.app").expect("the Finder is an app");
            assert_eq!(identifier.as_deref(), Some("com.apple.finder"));
            assert!(!name.is_empty());
            // Whatever its name says, a folder is no app.
            assert!(super::super::bundle("/System/Library").is_none());
            assert!(super::super::bundle("/System/Library/CoreServices/Finder.app/Contents/MacOS/Finder").is_none());
        }

        #[test]
        fn knows_the_keyboard_apps_by_bundle_id() {
            for id in [
                "com.reai.board-light",
                "com.reai.board-driver-v2",
                "com.reai.board-v3",
            ] {
                assert!(is_keyboard_app(id), "{id}");
            }
            for id in ["com.reai.other", "com.apple.Safari", ""] {
                assert!(!is_keyboard_app(id), "{id}");
            }
        }

        /// Exercises the system calls: the answer depends on what else is
        /// running, so only check what must hold either way.
        #[test]
        fn lists_processes_without_blowing_up() {
            assert!(all_pids().contains(&(std::process::id() as i32)));
            assert!(!is_other_app(std::process::id() as i32));
            // One entry per process, by pid.
            let apps = keyboard_apps();
            assert!(apps.windows(2).all(|pair| pair[0].pid < pair[1].pid));
            assert!(apps.iter().all(|app| app.pid > 0 && !app.name.is_empty()));
        }
    }
}
