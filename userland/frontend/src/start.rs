//! The first program of all, on a handheld with a film for the start. The boot loader loads it together with the kernel
//! (`tools/early-film.sh`). It has the film played by a second process of itself, and meanwhile does what the kernel would
//! do without it: find the system on the card, and start that.

use std::convert::Infallible;
use std::ffi::OsStr;
use std::fs::{self, File};
use std::io::{self, Read};
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread;
use std::time::Duration;

use rustix::mount::{MountFlags, mount, mount_bind, mount_move};
use rustix::process::{chdir, chroot};

use crate::app::early::{self, Notes};
use crate::app::splash::{Cue, MARK};

/// This program, for the kernel.
const SELF: &str = "/init";
const FILM: &str = "/splash.ivf";
/// What the second process gets to hear.
const PLAY: &str = "play";
/// Where the card's system is until it becomes everything.
const SYSTEM: &str = "/system";
/// Between two looks for the card.
const GLANCE: Duration = Duration::from_millis(5);
/// Between two tries when something is really wrong. The kernel would stop there and then.
const PAUSE: Duration = Duration::from_secs(1);
/// Where a card's first sector has its number.
const CARD_NUMBER: usize = 440;

/// Runs it. Comes back only as the film's process.
pub fn run() {
    if std::env::args_os().nth(1).as_deref() == Some(OsStr::new(PLAY)) {
        if let Err(error) = early::play(Path::new(FILM)) {
            eprintln!("rg-start: the film: {error}");
        }
        return;
    }
    let notes = prepare().and_then(|()| start_film());
    let notes = notes.inspect_err(|error| eprintln!("rg-start: the film: {error}"));
    loop {
        // It only comes back when that did not work, and the kernel stops when this program ends.
        let Err(error) = start_system(notes.as_ref().ok());
        eprintln!("rg-start: the system: {error}");
        thread::sleep(PAUSE);
    }
}

/// What both processes need.
fn prepare() -> io::Result<()> {
    for (kind, place, options) in [
        ("devtmpfs", "/dev", None),
        ("proc", "/proc", None),
        ("sysfs", "/sys", None),
        // As in /etc/init.d/rcS, which finds it there.
        ("tmpfs", "/run", Some(c"mode=755")),
    ] {
        fs::create_dir_all(place)?;
        mount(kind, place, kind, MountFlags::empty(), options)?;
    }
    Ok(())
}

fn start_film() -> io::Result<Notes> {
    let (notes, lock) = Notes::begin(Path::new(early::FOLDER))?;
    // The menus have a film too, for a card whose boot loader does not know this program.
    File::create(MARK)?;
    Command::new(SELF)
        .arg(PLAY)
        .stdin(Stdio::from(lock))
        .spawn()?;
    Ok(notes)
}

/// Mounts the card's system and becomes its first program.
fn start_system(notes: Option<&Notes>) -> io::Result<Infallible> {
    let arguments = fs::read_to_string("/proc/cmdline")?;
    let root = root_number(&arguments).ok_or(io::ErrorKind::InvalidInput)?;
    let partition = loop {
        if let Some(partition) = find_partition(root)? {
            break partition;
        }
        thread::sleep(GLANCE);
    };
    fs::create_dir_all(SYSTEM)?;
    mount(partition, SYSTEM, "ext4", MountFlags::empty(), None)?;
    let system = Path::new(SYSTEM);
    // The very first starts have something to say on the screen: see rg-screen.
    if !system.join("games").exists() || system.join("etc/rg-games-tried").exists() {
        notes.map_or(Ok(()), |notes| notes.tell(Cue::Stop))?;
    }
    // The film's process keeps the places it knows, so these are not moved.
    mount(
        "devtmpfs",
        system.join("dev"),
        "devtmpfs",
        MountFlags::empty(),
        None,
    )?;
    mount_bind("/run", system.join("run"))?;
    chdir(SYSTEM)?;
    mount_move(".", "/")?;
    chroot(".")?;
    chdir("/")?;
    Err(Command::new("/sbin/init").exec())
}

/// The numbers of the card and the partition from the kernel's arguments: `root=PARTUUID=34885350-02`.
fn root_number(arguments: &str) -> Option<(u32, u8)> {
    let mut words = arguments.split_whitespace();
    let root = words.find_map(|word| word.strip_prefix("root=PARTUUID="))?;
    let (card, partition) = root.split_once('-')?;
    let card = u32::from_str_radix(card, 16).ok()?;
    Some((card, u8::from_str_radix(partition, 16).ok()?))
}

/// The partition's file, once the kernel has found the card.
fn find_partition((card, partition): (u32, u8)) -> io::Result<Option<PathBuf>> {
    for disk in fs::read_dir("/sys/block")?.flatten() {
        let name = disk.file_name();
        let name = name.to_string_lossy();
        let path = partition_path(&name, partition);
        if path.exists() && card_number(&Path::new("/dev").join(&*name)).is_ok_and(|it| it == card)
        {
            return Ok(Some(path));
        }
    }
    Ok(None)
}

/// `mmcblk0p2`, but `vda2`.
fn partition_path(disk: &str, partition: u8) -> PathBuf {
    let between = if disk.ends_with(|last: char| last.is_ascii_digit()) {
        "p"
    } else {
        ""
    };
    format!("/dev/{disk}{between}{partition}").into()
}

fn card_number(disk: &Path) -> io::Result<u32> {
    let mut sector = [0; 512];
    File::open(disk)?.read_exact(&mut sector)?;
    let number = sector.iter().skip(CARD_NUMBER).take(4).rev();
    Ok(number.fold(0, |all, byte| all << 8 | u32::from(*byte)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_folder::test_folder;

    #[test]
    fn the_kernels_arguments_name_the_system() {
        let arguments = "root=PARTUUID=34885350-02 rootwait rw console=tty0";
        assert_eq!(root_number(arguments), Some((0x3488_5350, 2)));
        assert_eq!(root_number("root=/dev/vda2 rw"), None);
        assert_eq!(root_number(""), None);
    }

    #[test]
    fn partitions_are_named_after_their_disk() {
        assert_eq!(partition_path("mmcblk0", 2), Path::new("/dev/mmcblk0p2"));
        assert_eq!(partition_path("vda", 2), Path::new("/dev/vda2"));
    }

    #[test]
    fn a_card_has_its_number_in_the_first_sector() {
        let card = test_folder("card-number").join("card");
        let mut sector = [0; 512];
        sector[440..444].copy_from_slice(&[0x50, 0x53, 0x88, 0x34]);
        fs::write(&card, sector).unwrap();
        assert_eq!(card_number(&card).unwrap(), 0x3488_5350);
    }
}
