//! What `rg-wifi` says about the networks on the air, whose names anyone nearby can choose.
#![no_main]

use libfuzzer_sys::fuzz_target;
use rg_front::limits::{NETWORK_NAME_MAX_LENGTH, NETWORKS_MAX};
use rg_front::wifi::{Name, read_heard, read_status, read_strength};

fn check(name: &Name) {
    let hex = name.to_hex();
    assert!((2..=2 * NETWORK_NAME_MAX_LENGTH).contains(&hex.len()));
    assert_eq!(Name::from_hex(&hex).as_ref(), Some(name));
    assert!(!name.to_string().contains(char::is_control));
}

fuzz_target!(|text: &str| {
    let heard = read_heard(text);
    assert!(heard.len() <= NETWORKS_MAX);
    for network in &heard {
        check(&network.name);
        assert!((1..=4).contains(&network.bars));
    }
    assert!(read_strength(text).is_none_or(|bars| (1..=4).contains(&bars)));
    let status = read_status(text);
    assert!(status.saved.len() <= NETWORKS_MAX);
    let names = status.saved.iter().chain(&status.now).chain(&status.next);
    names.for_each(check);
});
