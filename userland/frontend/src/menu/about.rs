//! What there is to know about the handheld. Only for reading.

use super::page::{Page, Step, hint};
use super::request::Request;
use super::view::{Body, Row};
use super::world::World;
use crate::key::Key;

#[derive(Clone, Copy, Debug)]
pub(crate) struct AboutPage;

impl AboutPage {
    pub(crate) fn new(world: &mut World) -> Self {
        world.requests.push(Request::LookAtHandheld);
        Self
    }

    #[expect(clippy::unused_self, reason = "every screen is pressed like this")]
    pub(crate) fn press(self, key: Key) -> Step {
        if key == Key::B {
            Step::Back
        } else {
            Step::Stay
        }
    }

    #[expect(clippy::unused_self, reason = "every screen has its page like this")]
    pub(crate) fn page(self, world: &World) -> Page {
        let facts = &world.facts;
        let rows = |rows: Vec<(&str, String)>| {
            let known = rows.into_iter().filter(|(_, value)| !value.is_empty());
            known.map(|(label, value)| Row::new(label, value)).collect()
        };
        let handheld = rows(vec![
            ("Model", facts.model.clone()),
            ("Processor", facts.processor.clone()),
            ("Memory", facts.memory_text()),
            ("Screen", facts.screen_text()),
            ("SD card", facts.card_text()),
            ("Chip ID", facts.chip_text()),
        ]);
        let software = rows(vec![
            ("System", facts.system.clone()),
            ("Menus", env!("CARGO_PKG_VERSION").to_owned()),
            ("Linux", facts.linux.clone()),
        ]);
        Page {
            title: "System information".to_owned(),
            aside: Some(String::new()),
            body: Body::Facts(vec![("Handheld", handheld), ("Software", software)]),
            hints: vec![hint("B", "Back")],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::request::Event;
    use super::super::try_out::TryOut;
    use crate::about::read_facts;

    #[test]
    fn only_what_is_known_is_shown() {
        let mut menus = TryOut::new(1000, &[]);
        menus.at_setting("System information").press("A");
        menus.shows(&["Handheld:\nSoftware:\n  Menus | 0.1.0\n", "[B Back]"]);
        let facts = read_facts("model Anbernic RG34XX-SP\nmemory 2036000\nlinux 7.4.0\n");
        menus.menus.handle(Event::Facts(facts));
        menus.press("DOWN A").shows(&[
            "Model | Anbernic RG34XX-SP\n  Memory | 2 GB\nSoftware:",
            "Linux | 7.4.0",
        ]);
        menus.press("B").shows(&["> System information\n"]);
    }
}
