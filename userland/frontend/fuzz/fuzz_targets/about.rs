//! What `rg-about` says about the handheld, some of which comes from the drive or the boot loader.
#![no_main]

use libfuzzer_sys::fuzz_target;
use rg_front::about::read_facts;

fuzz_target!(|text: &str| {
    let facts = read_facts(text);
    for shown in [
        &facts.model,
        &facts.processor,
        &facts.memory_text(),
        &facts.screen_text(),
        &facts.card_text(),
        &facts.chip_text(),
        &facts.system,
        &facts.linux,
    ] {
        assert!(shown.chars().count() < 200);
        assert!(!shown.contains(char::is_control));
    }
});
