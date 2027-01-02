//! The built-in screen, through the kernel's mode setting with plain buffers.

mod overlay;

use std::fmt;
use std::fs::File;
use std::io;
use std::os::fd::{AsFd, AsRawFd, BorrowedFd, RawFd};

use drm::buffer::{Buffer as _, DrmFourcc, Handle};
use drm::control::{
    Device as ControlDevice, Event, Mode, PageFlipFlags, RawResourceHandle, connector, crtc,
    dumbbuffer::DumbMapping, framebuffer,
};
use rustix::event::{PollFd, PollFlags, Timespec, poll};
use rustix::io::retry_on_intr;

use crate::draw::pixel::Pixel;
pub use overlay::Overlay;

const SIZE: (u16, u16) = (720, 480);
/// A picture appears within 17 ms. After this long it never will.
const FLIP_TIMEOUT: Timespec = Timespec {
    tv_sec: 1,
    tv_nsec: 0,
};

struct Card(File);

impl AsFd for Card {
    fn as_fd(&self) -> BorrowedFd<'_> {
        self.0.as_fd()
    }
}
impl drm::Device for Card {}
impl ControlDevice for Card {}

/// What the screen is about to change.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Change {
    Picture,
    Overlay,
}

struct Buffer {
    framebuffer: framebuffer::Handle,
    row: usize,
    pitch: usize,
    pixels: DumbMapping<'static>,
}

/// A buffer of the screen's size and format that the graphics chip has drawn into.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ChipBuffer {
    handle: Handle,
    pitch: u32,
}

impl ChipBuffer {
    /// From the kernel's number for its memory and the length of a row in bytes. There is no number 0.
    #[must_use]
    pub fn new(handle: u32, pitch: u32) -> Option<Self> {
        let handle = RawResourceHandle::new(handle)?.into();
        Some(Self { handle, pitch })
    }
}

impl drm::buffer::Buffer for ChipBuffer {
    fn size(&self) -> (u32, u32) {
        (SIZE.0.into(), SIZE.1.into())
    }

    fn format(&self) -> DrmFourcc {
        DrmFourcc::Xrgb8888
    }

    fn pitch(&self) -> u32 {
        self.pitch
    }

    fn handle(&self) -> Handle {
        self.handle
    }
}

/// A [`ChipBuffer`] that the screen can show.
#[derive(Clone, Copy, Debug)]
pub struct Adopted(framebuffer::Handle);

#[derive(Clone, Copy)]
struct Output {
    connector: connector::Handle,
    crtc: crtc::Handle,
    mode: Mode,
}

/// The screen, for as long as this value lives. Another program can have it once this is dropped.
pub struct Screen {
    card: Card,
    output: Output,
    visible: Buffer,
    spare: Buffer,
    /// The kernel takes one change at a time.
    pending: Option<Change>,
    appeared: Option<u32>,
    refreshes: f64,
}

impl fmt::Debug for Screen {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("Screen").finish_non_exhaustive()
    }
}

impl Screen {
    /// Takes the built-in screen and makes it black.
    ///
    /// # Errors
    ///
    /// When there is no such screen, or another program is using it.
    pub fn open() -> io::Result<Self> {
        Self::open_with(&[])
    }

    /// Takes the built-in screen, and has this picture on it from the first moment.
    ///
    /// # Errors
    ///
    /// See [`Self::open`].
    pub fn open_with(picture: &[Pixel]) -> io::Result<Self> {
        let (card, output) = find()?;
        drm::Device::acquire_master_lock(&card)?;
        let mut screen = Self::with(card, output)?;
        screen.visible.fill(picture);
        screen.light_up()?;
        Ok(screen)
    }

    /// Prepares everything while another program still has the screen. Nothing can be shown before [`Self::take_over`].
    ///
    /// # Errors
    ///
    /// When there is no such screen.
    pub fn open_behind() -> io::Result<Self> {
        let (card, output) = find()?;
        Self::with(card, output)
    }

    /// Takes the screen from the program before, whose picture stays until the first [`Self::show`].
    ///
    /// # Errors
    ///
    /// When that program has not let go of it.
    pub fn take_over(&mut self) -> io::Result<()> {
        drm::Device::acquire_master_lock(&self.card)?;
        // Its picture went with it if it crashed.
        if self
            .card
            .get_crtc(self.output.crtc)?
            .framebuffer()
            .is_none()
        {
            self.light_up()?;
        }
        Ok(())
    }

    fn with(card: Card, output: Output) -> io::Result<Self> {
        Ok(Self {
            visible: Buffer::new(&card, SIZE, DrmFourcc::Xrgb8888)?,
            spare: Buffer::new(&card, SIZE, DrmFourcc::Xrgb8888)?,
            card,
            pending: None,
            appeared: None,
            refreshes: refreshes_a_second(&output.mode),
            output,
        })
    }

    /// Sets the screen up from scratch.
    fn light_up(&self) -> io::Result<()> {
        let Output {
            connector,
            crtc,
            mode,
        } = self.output;
        let shown = Some(self.visible.framebuffer);
        self.card
            .set_crtc(crtc, shown, (0, 0), &[connector], Some(mode))
    }

    /// Lets another program take the screen. What is on it stays until then, or until this value is dropped.
    ///
    /// # Errors
    ///
    /// When it was not ours.
    pub fn offer(&self) -> io::Result<()> {
        drm::Device::release_master_lock(&self.card)
    }

    /// Waits until the last picture given to [`Self::show`] is on the screen.
    ///
    /// # Errors
    ///
    /// When it does not appear.
    pub fn wait(&mut self) -> io::Result<()> {
        if self.is_done_within(&FLIP_TIMEOUT)? {
            Ok(())
        } else {
            Err(io::ErrorKind::TimedOut.into())
        }
    }

    /// Whether [`Self::show`] would not have to wait now.
    ///
    /// # Errors
    ///
    /// When the screen stops working.
    pub fn is_ready(&mut self) -> io::Result<bool> {
        self.is_done_within(&Timespec::default())
    }

    fn is_done_within(&mut self, time: &Timespec) -> io::Result<bool> {
        while let Some(change) = self.pending {
            let mut waiting = [PollFd::new(&self.card, PollFlags::IN)];
            if retry_on_intr(|| poll(&mut waiting, Some(time)))? == 0 {
                return Ok(false);
            }
            for event in self.card.receive_events()? {
                if let Event::PageFlip(flip) = event {
                    self.pending = None;
                    if change == Change::Picture {
                        self.appeared = Some(flip.frame);
                    }
                }
            }
        }
        Ok(true)
    }

    /// How many times a second the screen shows a picture. 0 if it does not say.
    #[must_use]
    pub const fn refreshes_a_second(&self) -> f64 {
        self.refreshes
    }

    /// At which refresh of the screen the last picture appeared, for measuring. The screen counts them, 60 a second.
    #[must_use]
    pub const fn appeared(&self) -> Option<u32> {
        self.appeared
    }

    /// Shows a picture of the screen's size, row by row, once the one before it is on the screen.
    ///
    /// # Errors
    ///
    /// When the kernel refuses, such as when another program has taken the screen.
    pub fn show(&mut self, picture: &[Pixel]) -> io::Result<()> {
        self.wait()?;
        self.spare.fill(picture);
        self.flip_to(self.spare.framebuffer)?;
        std::mem::swap(&mut self.visible, &mut self.spare);
        Ok(())
    }

    fn flip_to(&mut self, framebuffer: framebuffer::Handle) -> io::Result<()> {
        self.card
            .page_flip(self.output.crtc, framebuffer, PageFlipFlags::EVENT, None)?;
        self.pending = Some(Change::Picture);
        Ok(())
    }

    /// The kernel's file for the screen, for setting up the graphics chip. It closes with this value.
    #[must_use]
    pub fn descriptor(&self) -> RawFd {
        self.card.as_fd().as_raw_fd()
    }

    /// Makes a buffer known to the screen, until [`Self::forget`] or for as long as this value lives.
    ///
    /// # Errors
    ///
    /// When the kernel does not take it.
    pub fn adopt(&mut self, buffer: &ChipBuffer) -> io::Result<Adopted> {
        self.card.add_framebuffer(buffer, 24, 32).map(Adopted)
    }

    /// Lets go of a buffer that is not on the screen any more.
    ///
    /// # Errors
    ///
    /// When the kernel does not know it.
    pub fn forget(&mut self, buffer: Adopted) -> io::Result<()> {
        self.card.destroy_framebuffer(buffer.0)
    }

    /// Shows a buffer without copying it, once the picture before it is on the screen.
    ///
    /// # Errors
    ///
    /// See [`Self::show`].
    pub fn show_adopted(&mut self, buffer: Adopted) -> io::Result<()> {
        self.wait()?;
        self.flip_to(buffer.0)
    }
}

impl Buffer {
    fn new(card: &Card, (width, height): (u16, u16), format: DrmFourcc) -> io::Result<Self> {
        let size = (width.into(), height.into());
        let depth = if format == DrmFourcc::Argb8888 {
            32
        } else {
            24
        };
        let buffer = card.create_dumb_buffer(size, format, 32)?;
        let framebuffer = card.add_framebuffer(&buffer, depth, 32)?;
        let pitch = usize::try_from(buffer.pitch()).map_err(io::Error::other)?;
        // The mapping borrows this small description, so it stays. The kernel frees the picture's memory itself when
        // the card is closed.
        let mut pixels = card.map_dumb_buffer(Box::leak(Box::new(buffer)))?;
        pixels.fill(0);
        Ok(Self {
            framebuffer,
            row: usize::from(width).saturating_mul(size_of::<Pixel>()),
            pitch,
            pixels,
        })
    }

    fn fill(&mut self, picture: &[Pixel]) {
        let rows = picture.as_flattened().chunks_exact(self.row);
        for (row, place) in rows.zip(self.pixels.chunks_exact_mut(self.pitch)) {
            if let Some(place) = place.get_mut(..self.row) {
                place.copy_from_slice(row);
            }
        }
    }
}

/// The mode's own number is rounded to a whole one.
fn refreshes_a_second(mode: &Mode) -> f64 {
    let (_, _, across) = mode.hsync();
    let (_, _, down) = mode.vsync();
    let pixels = f64::from(across) * f64::from(down);
    if pixels > 0.0 {
        f64::from(mode.clock()) * 1000.0 / pixels
    } else {
        0.0
    }
}

fn find() -> io::Result<(Card, Output)> {
    let found = (0..4).find_map(find_output);
    found.ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "there is no 720x480 screen"))
}

/// The card with this number, if the built-in screen hangs off it. The other card only draws.
fn find_output(number: u8) -> Option<(Card, Output)> {
    let path = format!("/dev/dri/card{number}");
    let card = Card(File::options().read(true).write(true).open(path).ok()?);
    let resources = card.resource_handles().ok()?;
    let output = resources.connectors().iter().find_map(|&connector| {
        let info = card.get_connector(connector, false).ok()?;
        // A television on HDMI can have the same size.
        if info.interface() == connector::Interface::HDMIA
            || info.state() == connector::State::Disconnected
        {
            return None;
        }
        let mode = *info.modes().iter().find(|mode| mode.size() == SIZE)?;
        let crtc = info.encoders().iter().find_map(|&encoder| {
            let possible = card.get_encoder(encoder).ok()?.possible_crtcs();
            resources.filter_crtcs(possible).first().copied()
        })?;
        Some(Output {
            connector,
            crtc,
            mode,
        })
    })?;
    Some((card, output))
}
