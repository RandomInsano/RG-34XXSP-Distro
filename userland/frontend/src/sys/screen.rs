//! The built-in screen, through the kernel's mode setting with plain buffers.

use std::fmt;
use std::fs::File;
use std::io;
use std::os::fd::{AsFd, BorrowedFd};

use drm::buffer::{Buffer as _, DrmFourcc};
use drm::control::{
    Device as ControlDevice, Event, Mode, PageFlipFlags, connector, crtc, dumbbuffer::DumbMapping,
    framebuffer,
};
use rustix::event::{PollFd, PollFlags, Timespec, poll};
use rustix::io::retry_on_intr;

use crate::draw::pixel::Pixel;
use crate::draw::{SCREEN_HEIGHT, SCREEN_WIDTH};

const SIZE: (u16, u16) = (720, 480);
const ROW_BYTES: usize = SCREEN_WIDTH * size_of::<Pixel>();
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

struct Buffer {
    framebuffer: framebuffer::Handle,
    pitch: usize,
    pixels: DumbMapping<'static>,
}

struct Output {
    connector: connector::Handle,
    crtc: crtc::Handle,
    mode: Mode,
}

/// The screen, for as long as this value lives. Another program can have it once this is dropped.
pub struct Screen {
    card: Card,
    crtc: crtc::Handle,
    visible: Buffer,
    spare: Buffer,
    flipping: bool,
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
        let (card, output) = (0..4)
            .find_map(find_output)
            .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "there is no 720x480 screen"))?;
        drm::Device::acquire_master_lock(&card)?;
        let visible = Buffer::new(&card)?;
        let spare = Buffer::new(&card)?;
        let connectors = [output.connector];
        let shown = Some(visible.framebuffer);
        card.set_crtc(output.crtc, shown, (0, 0), &connectors, Some(output.mode))?;
        Ok(Self {
            card,
            crtc: output.crtc,
            visible,
            spare,
            flipping: false,
        })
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
        while self.flipping {
            let mut waiting = [PollFd::new(&self.card, PollFlags::IN)];
            if retry_on_intr(|| poll(&mut waiting, Some(time)))? == 0 {
                return Ok(false);
            }
            let mut events = self.card.receive_events()?;
            self.flipping = !events.any(|event| matches!(event, Event::PageFlip(_)));
        }
        Ok(true)
    }

    /// Shows a picture of the screen's size, row by row, once the one before it is on the screen.
    ///
    /// # Errors
    ///
    /// When the kernel refuses, such as when another program has taken the screen.
    pub fn show(&mut self, picture: &[Pixel]) -> io::Result<()> {
        self.wait()?;
        self.spare.fill(picture);
        let framebuffer = self.spare.framebuffer;
        self.card
            .page_flip(self.crtc, framebuffer, PageFlipFlags::EVENT, None)?;
        std::mem::swap(&mut self.visible, &mut self.spare);
        self.flipping = true;
        Ok(())
    }
}

impl Buffer {
    fn new(card: &Card) -> io::Result<Self> {
        let (width, height) = SIZE;
        let size = (width.into(), height.into());
        let buffer = card.create_dumb_buffer(size, DrmFourcc::Xrgb8888, 32)?;
        let framebuffer = card.add_framebuffer(&buffer, 24, 32)?;
        let pitch = usize::try_from(buffer.pitch()).map_err(io::Error::other)?;
        // The mapping borrows this small description, so it stays. The kernel frees the picture's memory itself when
        // the card is closed.
        let mut pixels = card.map_dumb_buffer(Box::leak(Box::new(buffer)))?;
        pixels.fill(0);
        Ok(Self {
            framebuffer,
            pitch,
            pixels,
        })
    }

    fn fill(&mut self, picture: &[Pixel]) {
        let rows = picture.as_flattened().as_chunks::<ROW_BYTES>().0;
        let places = self.pixels.chunks_mut(self.pitch);
        for (row, place) in rows.iter().zip(places).take(SCREEN_HEIGHT) {
            if let Some(place) = place.get_mut(..ROW_BYTES) {
                place.copy_from_slice(row);
            }
        }
    }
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
