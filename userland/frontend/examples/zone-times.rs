//! Prints when each city's clocks change until 2100, to compare with what the time zone database says:
//! `cargo run --release --example zone-times > ours`, then `ci/make-zones.py --times COMPILED | diff ours -`.

use rg_front::zone::Zone;

const HALF_HOUR: usize = 1800;
const TEN_DAYS: u64 = 864_000;
const END: u64 = 4_102_444_800;
const LAST: u64 = 4_102_443_000;

fn main() {
    let mut zones: Vec<_> = Zone::all().collect();
    zones.sort_by_key(|zone| zone.name());
    for zone in zones {
        let ahead = |time: u64| zone.local(time).cast_signed().saturating_sub_unsigned(time);
        let mut last = None;
        let mut start = rg_front::date::CLOCK_WAS_SET;
        while start < END {
            let next = start.saturating_add(TEN_DAYS).min(END);
            let is_same = last == Some(ahead(start)) && ahead(next.min(LAST)) == ahead(start);
            if !is_same {
                for time in (start..next).step_by(HALF_HOUR) {
                    if last != Some(ahead(time)) {
                        last = Some(ahead(time));
                        println!("{} {time} {}", zone.name(), ahead(time));
                    }
                }
            }
            start = next;
        }
    }
}
