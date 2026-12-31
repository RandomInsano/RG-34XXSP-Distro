//! A small picture above the one on the screen. The display chip mixes the two while it sends them to the screen, so
//! whoever draws the picture below neither knows nor pays for it.

use std::fmt;
use std::io;

use drm::ClientCapability;
use drm::buffer::DrmFourcc;
use drm::control::atomic::AtomicModeReq;
use drm::control::{
    AtomicCommitFlags, Device as ControlDevice, RawResourceHandle, crtc, framebuffer, plane,
    property,
};

use super::{Buffer, Card, Change, Screen};
use crate::draw::pixel::Pixel;

/// The value of a layer's `type` when it is the one for the usual picture.
const PRIMARY: u64 = 1;

/// Where the kernel wants to know about a layer.
struct Properties {
    framebuffer: property::Handle,
    crtc: property::Handle,
    /// `CRTC_X`, `CRTC_Y`, `CRTC_W` and `CRTC_H`: where on the screen.
    place: [property::Handle; 4],
    /// `SRC_X`, `SRC_Y`, `SRC_W` and `SRC_H`: which part of the buffer, in 65536ths of a pixel.
    part: [property::Handle; 4],
}

/// A layer above the screen's picture, with memory for two pictures of a fixed size. The fourth byte of its pixels says
/// how much they cover: from 0, not at all, to 255. The colours are plain, not multiplied by that already: seen on the
/// handheld with `ci/try-overlay.sh`, "squares".
pub struct Overlay {
    plane: plane::Handle,
    properties: Properties,
    size: (u16, u16),
    visible: Buffer,
    spare: Buffer,
    is_shown: bool,
}

impl fmt::Debug for Overlay {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("Overlay").finish_non_exhaustive()
    }
}

impl Overlay {
    /// Finds a free layer above the screen's picture. Nothing shows yet.
    ///
    /// # Errors
    ///
    /// When the display chip has none.
    pub fn new(screen: &Screen, size: (u16, u16)) -> io::Result<Self> {
        let card = &screen.card;
        drm::Device::set_client_capability(card, ClientCapability::UniversalPlanes, true)?;
        drm::Device::set_client_capability(card, ClientCapability::Atomic, true)?;
        let plane = find_plane(card, screen.output.crtc)?;
        Ok(Self {
            plane,
            properties: Properties::of(card, plane)?,
            size,
            visible: Buffer::new(card, size, DrmFourcc::Argb8888)?,
            spare: Buffer::new(card, size, DrmFourcc::Argb8888)?,
            is_shown: false,
        })
    }

    /// Shows a picture of this layer's size, row by row, with its top left corner here. It waits for a change of the
    /// screen that is under way, but not for its own.
    ///
    /// # Errors
    ///
    /// When the kernel refuses, such as when it would not fit on the screen.
    pub fn show(
        &mut self,
        screen: &mut Screen,
        picture: &[Pixel],
        at: (u16, u16),
    ) -> io::Result<()> {
        screen.wait()?;
        self.spare.fill(picture);
        let request = self.request(Some((self.spare.framebuffer, screen.output.crtc)), at);
        screen.change_overlay(request)?;
        std::mem::swap(&mut self.visible, &mut self.spare);
        self.is_shown = true;
        Ok(())
    }

    /// Takes the picture away, if there is one.
    ///
    /// # Errors
    ///
    /// See [`Self::show`].
    pub fn hide(&mut self, screen: &mut Screen) -> io::Result<()> {
        // The kernel refuses a change that touches no screen.
        if self.is_shown {
            screen.wait()?;
            screen.change_overlay(self.request(None, (0, 0)))?;
            self.is_shown = false;
        }
        Ok(())
    }

    fn request(
        &self,
        shown: Option<(framebuffer::Handle, crtc::Handle)>,
        (x, y): (u16, u16),
    ) -> AtomicModeReq {
        let mut request = AtomicModeReq::new();
        let mut set = |property, value| {
            request.add_raw_property(self.plane.into(), property, value);
        };
        let number = |handle: RawResourceHandle| u64::from(u32::from(handle));
        let (buffer, crtc) = shown.map_or((0, 0), |(buffer, crtc)| {
            (number(buffer.into()), number(crtc.into()))
        });
        set(self.properties.framebuffer, buffer);
        set(self.properties.crtc, crtc);
        let (width, height) = self.size;
        for (property, value) in self.properties.place.iter().zip([x, y, width, height]) {
            set(*property, value.into());
        }
        for (property, value) in self.properties.part.iter().zip([0, 0, width, height]) {
            set(*property, u64::from(value) << 16);
        }
        request
    }
}

impl Screen {
    fn change_overlay(&mut self, request: AtomicModeReq) -> io::Result<()> {
        let flags = AtomicCommitFlags::NONBLOCK | AtomicCommitFlags::PAGE_FLIP_EVENT;
        self.card.atomic_commit(flags, request)?;
        self.pending = Some(Change::Overlay);
        Ok(())
    }
}

impl Properties {
    fn of(card: &Card, plane: plane::Handle) -> io::Result<Self> {
        let find = |name| find_property(card, plane, name).map(|(handle, _)| handle);
        Ok(Self {
            framebuffer: find("FB_ID")?,
            crtc: find("CRTC_ID")?,
            place: [
                find("CRTC_X")?,
                find("CRTC_Y")?,
                find("CRTC_W")?,
                find("CRTC_H")?,
            ],
            part: [
                find("SRC_X")?,
                find("SRC_Y")?,
                find("SRC_W")?,
                find("SRC_H")?,
            ],
        })
    }
}

/// A property of a layer, and its value now.
fn find_property(
    card: &Card,
    plane: plane::Handle,
    name: &str,
) -> io::Result<(property::Handle, u64)> {
    for (&handle, &value) in &card.get_properties(plane)? {
        if card.get_property(handle)?.name().to_bytes() == name.as_bytes() {
            return Ok((handle, value));
        }
    }
    let message = format!("the display chip's layers have no {name}");
    Err(io::Error::new(io::ErrorKind::Unsupported, message))
}

/// The highest layer that can be see-through, if it is above the usual picture.
fn find_plane(card: &Card, crtc: crtc::Handle) -> io::Result<plane::Handle> {
    let resources = card.resource_handles()?;
    let mut picture = 0;
    let mut layers = Vec::new();
    for plane in card.plane_handles()? {
        let info = card.get_plane(plane)?;
        if !resources
            .filter_crtcs(info.possible_crtcs())
            .contains(&crtc)
        {
            continue;
        }
        let (_, height) = find_property(card, plane, "zpos")?;
        if find_property(card, plane, "type")?.1 == PRIMARY {
            picture = height;
        } else if is_see_through(&info) {
            layers.push((height, plane));
        }
    }
    layers.retain(|(height, _)| *height > picture);
    let highest = layers.into_iter().max_by_key(|(height, _)| *height);
    let missing = || {
        io::Error::new(
            io::ErrorKind::Unsupported,
            "no free layer above the picture",
        )
    };
    highest.map(|(_, plane)| plane).ok_or_else(missing)
}

fn is_see_through(layer: &plane::Info) -> bool {
    let mut formats = layer.formats().iter();
    formats.any(|&format| DrmFourcc::try_from(format) == Ok(DrmFourcc::Argb8888))
}
