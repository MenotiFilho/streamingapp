//! A libmanette mapping for the gamepads it does not know (#453).
//!
//! WebKitGTK reads gamepads through libmanette, which reports the D-pad of a pad
//! it has no mapping for as a hat, and WebKit drops hats. The kernel's `xpad`
//! gives every pad it drives the same layout, so one line per GUID does it.
//!
//! libmanette reads the lines when WebKit first asks for gamepads and again
//! each time the file changes, so a line may be written at any moment.

use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

use gtk::{gio, glib};

/// How often sysfs is asked for a pad plugged in since the start.
const LOOK: Duration = Duration::from_secs(1);

/// Where the kernel lists its input devices.
const INPUT_CLASS: &str = "/sys/class/input";

/// The mappings inside libmanette, registered when WebKitGTK loads it.
const DATABASE: &str = "/org/gnome/Manette/gamecontrollerdb";

/// The layout `xpad` gives, in the terms of SDL's `gamecontrollerdb`. No comma
/// in the name, nor the words libmanette filters lines by.
const LAYOUT: &str = "xpad gamepad (streamingapp),\
a:b0,b:b1,x:b2,y:b3,back:b6,guide:b8,start:b7,leftstick:b9,rightstick:b10,\
leftshoulder:b4,rightshoulder:b5,dpup:h0.1,dpdown:h0.4,dpleft:h0.8,dpright:h0.2,\
leftx:a0,lefty:a1,rightx:a3,righty:a4,lefttrigger:a2,righttrigger:a5,platform:Linux,";

/// What the kernel says of one input device.
#[derive(Clone, Debug)]
struct Pad {
    driver: String,
    /// Bus, vendor, product and version.
    id: [u16; 4],
    /// The `capabilities/key` and `capabilities/abs` bitmaps, as sysfs spells them.
    keys: String,
    abs: String,
}

/// What the first pass, before the webview, has to say once there is a log.
pub struct Supplied {
    file: PathBuf,
    /// Only in a Flatpak is the file the Host's own.
    ours: bool,
    outcome: io::Result<Vec<String>>,
}

/// Write the mappings for the pads plugged in now. Before the webview exists.
pub fn prepare() -> Supplied {
    // The same answer libmanette gets, in this process.
    let file = glib::user_config_dir().join("libmanette/gamecontrollerdb");
    let ours = Path::new("/.flatpak-info").exists();
    let outcome = pass(&file, ours);
    Supplied {
        file,
        ours,
        outcome,
    }
}

/// Log the first pass, and go on looking for pads plugged in later.
///
/// Outside a Flatpak the file is the person's, shared with every program that
/// uses libmanette, so it is only said what could be added to it.
pub fn watch(first: Supplied) {
    let Supplied {
        file,
        ours,
        outcome,
    } = first;
    let mut failed = report(&file, ours, outcome, None);
    if !ours {
        return;
    }
    std::thread::spawn(move || loop {
        std::thread::sleep(LOOK);
        let outcome = pass(&file, ours);
        failed = report(&file, ours, outcome, failed);
    });
}

/// Say what a pass did, and a failure only when it is not the one already said.
fn report(
    file: &Path,
    ours: bool,
    outcome: io::Result<Vec<String>>,
    failed: Option<String>,
) -> Option<String> {
    match outcome {
        Ok(guids) => {
            for guid in guids {
                if ours {
                    tracing::info!(%guid, file = %file.display(), "gamepad mapping added");
                } else {
                    tracing::info!(
                        line = %format!("{guid},{LAYOUT}"),
                        file = %file.display(),
                        "a gamepad has no mapping, and its D-pad will not work without this line",
                    );
                }
            }
            None
        }
        Err(error) => {
            let message = error.to_string();
            if failed.as_deref() != Some(&message) {
                tracing::warn!(%error, file = %file.display(), "no gamepad mapping was added");
            }
            Some(message)
        }
    }
}

/// The GUIDs that lacked a mapping: added to `file` when `write`, only named
/// otherwise.
fn pass(file: &Path, write: bool) -> io::Result<Vec<String>> {
    let pads = connected(Path::new(INPUT_CLASS));
    if !pads.iter().any(is_usual_xpad) {
        return Ok(Vec::new());
    }
    // Without the database there is no telling which pads it covers, and a line
    // of the Host's would override it.
    let database = gio::resources_lookup_data(DATABASE, gio::ResourceLookupFlags::NONE)
        .map_err(io::Error::other)?;
    if write {
        supply(&pads, file, &database)
    } else {
        let person = read(file)?;
        Ok(pads
            .iter()
            .filter(|pad| line_to_add(pad, &person, &database).is_some())
            .map(|pad| guid(pad.id))
            .collect())
    }
}

/// libmanette's GUID: each of the four numbers as a big-endian 32-bit one.
fn guid(id: [u16; 4]) -> String {
    id.iter()
        .map(|&number| format!("{:08x}", u32::from(number).to_be()))
        .collect()
}

/// The codes set in a sysfs bitmap: words of the kernel's `long`, highest first.
fn codes(bitmap: &str) -> Vec<usize> {
    let width = usize::BITS as usize;
    bitmap
        .split_whitespace()
        .rev()
        .enumerate()
        .flat_map(|(index, word)| {
            let word = usize::from_str_radix(word, 16).unwrap_or(0);
            (0..width)
                .filter(move |bit| word & (1 << bit) != 0)
                .map(move |bit| index * width + bit)
        })
        .collect()
}

/// Whether the line's `bN`, `aN` and `h0` mean on this pad what they say.
///
/// libmanette numbers the buttons from `BTN_MISC` up in code order, so only the
/// codes up to the last usual one decide: a share button or paddles come after.
/// Axes it numbers by code.
fn is_usual_xpad(pad: &Pad) -> bool {
    // A B X Y, the shoulders, select, start, mode and the two sticks.
    const BUTTONS: [usize; 11] = [
        0x130, 0x131, 0x133, 0x134, 0x136, 0x137, 0x13a, 0x13b, 0x13c, 0x13d, 0x13e,
    ];
    // Sticks and triggers (ABS_X to ABS_RZ), and the hat.
    const AXES: [usize; 8] = [0, 1, 2, 3, 4, 5, 0x10, 0x11];
    let buttons = codes(&pad.keys)
        .into_iter()
        .filter(|code| (0x100..=0x13e).contains(code));
    pad.driver == "xpad" && buttons.eq(BUTTONS) && codes(&pad.abs) == AXES
}

/// Whether a `gamecontrollerdb` says anything of this GUID.
fn has_entry(database: &[u8], guid: &str) -> bool {
    database.split(|&byte| byte == b'\n').any(|line| {
        line.trim_ascii()
            .split(|&byte| byte == b',')
            .next()
            .is_some_and(|first| first.eq_ignore_ascii_case(guid.as_bytes()))
    })
}

/// The line `person`'s file lacks for this pad, if the Host is to add one.
///
/// A line of the person's file wins over libmanette's `database`, so a pad the
/// database covers gets none: it may know more of it, such as its paddles.
fn line_to_add(pad: &Pad, person: &[u8], database: &[u8]) -> Option<String> {
    let guid = guid(pad.id);
    let mapped = has_entry(person, &guid) || has_entry(database, &guid);
    (is_usual_xpad(pad) && !mapped).then(|| format!("{guid},{LAYOUT}"))
}

/// The person's file, empty where there is none yet.
fn read(file: &Path) -> io::Result<Vec<u8>> {
    match fs::read(file) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(Vec::new()),
        read => read,
    }
}

/// Add to `file` the lines it lacks, after what it holds. The GUIDs added.
fn supply(pads: &[Pad], file: &Path, database: &[u8]) -> io::Result<Vec<String>> {
    let mut content = read(file)?;
    let mut added = Vec::new();
    for pad in pads {
        let Some(line) = line_to_add(pad, &content, database) else {
            continue;
        };
        if content.last().is_some_and(|&byte| byte != b'\n') {
            content.push(b'\n');
        }
        content.extend_from_slice(line.as_bytes());
        content.push(b'\n');
        added.push(guid(pad.id));
    }
    if !added.is_empty() {
        replace(file, &content)?;
    }
    Ok(added)
}

/// Write beside `file` and rename over it, so it is never seen half written.
fn replace(file: &Path, content: &[u8]) -> io::Result<()> {
    let permissions = match file.symlink_metadata() {
        Ok(metadata) if metadata.is_symlink() => {
            return Err(io::Error::other("the file is a symlink"));
        }
        Ok(metadata) => Some(metadata.permissions()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => None,
        Err(error) => return Err(error),
    };
    if let Some(directory) = file.parent() {
        fs::create_dir_all(directory)?;
    }
    let beside = file.with_extension("streamingapp-tmp");
    let written = fs::File::create(&beside).and_then(|mut temporary| {
        if let Some(permissions) = permissions {
            temporary.set_permissions(permissions)?;
        }
        temporary.write_all(content)?;
        temporary.sync_all()?;
        fs::rename(&beside, file)
    });
    if written.is_err() {
        let _ = fs::remove_file(&beside);
    }
    written
}

/// The event devices under `class`, which are the ones libmanette reads. One
/// that cannot be read in full is left out.
fn connected(class: &Path) -> Vec<Pad> {
    let Ok(entries) = fs::read_dir(class) else {
        return Vec::new();
    };
    entries
        .flatten()
        .filter(|entry| entry.file_name().to_string_lossy().starts_with("event"))
        .filter_map(|entry| {
            let device = entry.path().join("device");
            let driver = fs::read_link(device.join("device/driver")).ok()?;
            let read = |name: &str| fs::read_to_string(device.join(name)).ok();
            let id = |name: &str| u16::from_str_radix(read(name)?.trim(), 16).ok();
            Some(Pad {
                driver: driver.file_name()?.to_string_lossy().into_owned(),
                id: [
                    id("id/bustype")?,
                    id("id/vendor")?,
                    id("id/product")?,
                    id("id/version")?,
                ],
                keys: read("capabilities/key")?,
                abs: read("capabilities/abs")?,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const GUID: &str = "03000000c82d00000b31000014010000";
    const LINE: &str = "03000000c82d00000b31000014010000,xpad gamepad (streamingapp),\
a:b0,b:b1,x:b2,y:b3,back:b6,guide:b8,start:b7,leftstick:b9,rightstick:b10,\
leftshoulder:b4,rightshoulder:b5,dpup:h0.1,dpdown:h0.4,dpleft:h0.8,dpright:h0.2,\
leftx:a0,lefty:a1,rightx:a3,righty:a4,lefttrigger:a2,righttrigger:a5,platform:Linux,";

    fn pad() -> Pad {
        Pad {
            driver: "xpad".into(),
            id: [0x0003, 0x2dc8, 0x310b, 0x0114],
            keys: "7cdb000000000000 0 0 0 0".into(),
            abs: "3003f".into(),
        }
    }

    /// The key bitmap of the usual pad with these codes set as well.
    #[cfg(target_pointer_width = "64")]
    fn keys_with(codes: &[usize]) -> String {
        let mut words = [0u64; 12];
        words[4] = 0x7cdb_0000_0000_0000;
        for code in codes {
            words[code / 64] |= 1 << (code % 64);
        }
        words
            .iter()
            .rev()
            .map(|word| format!("{word:x} "))
            .collect()
    }

    #[test]
    fn an_xpad_pad_nobody_maps_gets_the_line_for_its_guid() {
        assert_eq!(line_to_add(&pad(), b"", b"").as_deref(), Some(LINE));
    }

    #[test]
    fn a_pad_the_person_or_the_database_already_maps_is_left_alone() {
        let entry = format!("  {GUID},Mine,a:b1,platform:Linux,\n");
        assert_eq!(line_to_add(&pad(), entry.as_bytes(), b""), None);
        assert_eq!(line_to_add(&pad(), b"", entry.as_bytes()), None);

        let comment = format!("# {GUID},Mine,a:b1,\n");
        assert!(line_to_add(&pad(), comment.as_bytes(), b"").is_some());
    }

    #[test]
    fn only_a_pad_xpad_drives_is_mapped() {
        let mut other = pad();
        other.driver = "hid-generic".into();
        assert_eq!(line_to_add(&other, b"", b""), None);
    }

    #[cfg(target_pointer_width = "64")]
    #[test]
    fn a_pad_whose_buttons_or_axes_are_not_the_usual_ones_is_not_guessed_at() {
        let line = |keys: String, abs: &str| {
            let mut odd = pad();
            (odd.keys, odd.abs) = (keys, abs.into());
            line_to_add(&odd, b"", b"")
        };

        // BTN_C and BTN_TL2 sit between the usual buttons and renumber them.
        assert_eq!(line(keys_with(&[0x132]), "3003f"), None);
        assert_eq!(line(keys_with(&[0x138, 0x139]), "3003f"), None);
        // A button missing, a D-pad of buttons with no hat, sticks left out.
        assert_eq!(line("7cda000000000000 0 0 0 0".into(), "3003f"), None);
        assert_eq!(line(keys_with(&[]), "3f"), None);
        assert_eq!(line(keys_with(&[]), "30024"), None);
        assert_eq!(line(String::new(), ""), None);

        // Share (KEY_RECORD) and paddles are numbered after the usual buttons.
        assert!(line(keys_with(&[167, 0x224]), "3003f").is_some());
    }

    fn scratch(name: &str) -> PathBuf {
        let path = std::env::temp_dir().join(format!(
            "streamingapp-gamepad-{name}-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).expect("a directory");
        path
    }

    #[test]
    fn the_line_is_added_after_what_the_person_has_and_only_once() {
        let directory = scratch("append");
        let file = directory.join("libmanette/gamecontrollerdb");

        assert_eq!(
            supply(&[pad(), pad()], &file, b"").expect("written"),
            [GUID]
        );
        assert_eq!(
            fs::read_to_string(&file).expect("read"),
            format!("{LINE}\n")
        );

        // No final newline, and a byte that is no UTF-8.
        fs::write(&file, b"# mine \xff").expect("written");
        supply(&[pad()], &file, b"").expect("written");
        let mut expected = b"# mine \xff\n".to_vec();
        expected.extend_from_slice(format!("{LINE}\n").as_bytes());
        assert_eq!(fs::read(&file).expect("read"), expected);

        assert!(supply(&[pad()], &file, b"").expect("read").is_empty());
        assert_eq!(fs::read(&file).expect("read"), expected);
        assert_eq!(fs::read_dir(file.parent().unwrap()).unwrap().count(), 1);
        fs::remove_dir_all(directory).expect("removed");
    }

    #[test]
    fn a_symlink_is_not_replaced() {
        let directory = scratch("symlink");
        let target = directory.join("target");
        fs::write(&target, "# mine\n").expect("written");
        let file = directory.join("gamecontrollerdb");
        std::os::unix::fs::symlink(&target, &file).expect("linked");

        assert!(supply(&[pad()], &file, b"").is_err());
        assert!(file.symlink_metadata().expect("there").is_symlink());
        assert_eq!(fs::read_to_string(&target).expect("read"), "# mine\n");
        fs::remove_dir_all(directory).expect("removed");
    }

    #[test]
    fn the_kernel_is_read_from_the_event_devices_of_sysfs() {
        let class = scratch("sysfs");
        let device = class.join("event3/device");
        fs::create_dir_all(device.join("id")).expect("made");
        fs::create_dir_all(device.join("capabilities")).expect("made");
        fs::create_dir_all(device.join("device")).expect("made");
        std::os::unix::fs::symlink("../drivers/xpad", device.join("device/driver"))
            .expect("linked");
        for (name, value) in [
            ("id/bustype", "0003\n"),
            ("id/vendor", "2dc8\n"),
            ("id/product", "310b\n"),
            ("id/version", "0114\n"),
            ("capabilities/key", "7cdb000000000000 0 0 0 0\n"),
            ("capabilities/abs", "3003f\n"),
        ] {
            fs::write(device.join(name), value).expect("written");
        }
        // The same device's joystick node, which libmanette does not read.
        std::os::unix::fs::symlink(class.join("event3"), class.join("js0")).expect("linked");

        let pads = connected(&class);
        assert_eq!(pads.len(), 1);
        assert_eq!(line_to_add(&pads[0], b"", b"").as_deref(), Some(LINE));
        fs::remove_dir_all(class).expect("removed");
    }
}
