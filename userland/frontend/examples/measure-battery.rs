//! Measures what a picture that moves, or a brighter screen, costs the battery. `ci/measure-battery.sh` runs it on the
//! handheld, on its cable: the battery's own sensor only measures while it charges. The cable is allowed so little that
//! the battery gets what the handheld leaves, so what one way of showing the menus takes more, the battery gets less.
//! The sensor reads almost twice too much, so each round also allows the cable a known amount more, and compares.

#[cfg(target_os = "linux")]
fn main() -> std::io::Result<()> {
    trial::run()
}

#[cfg(not(target_os = "linux"))]
fn main() {
    eprintln!("measure-battery: this only runs on the handheld");
}

#[cfg(target_os = "linux")]
#[expect(clippy::arithmetic_side_effects, reason = "a tool for developers")]
mod trial {
    use std::fs;
    use std::io;
    use std::thread;
    use std::time::{Duration, Instant};

    use rg_front::draw::canvas::Canvas;
    use rg_front::draw::motion::Pace;
    use rg_front::draw::screens::Painter;
    use rg_front::draw::shelf::Shelf;
    use rg_front::idle::RestFace;
    use rg_front::menu::view::{Body, Header, ListRow, RowsView, Side, View};
    use rg_front::sys::backlight;
    use rg_front::sys::screen::Screen;

    const BATTERY: &str = "/sys/class/power_supply/battery";
    const CABLE: &str = "/sys/class/power_supply/axp20x-usb";
    /// What the cable may give, and the step to compare with, in milliamperes. `measure-battery.sh` puts it back.
    const LIMIT: f64 = 500.0;
    const STEP: f64 = 100.0;
    /// The charger needs a moment to follow a change.
    const SETTLES: Duration = Duration::from_secs(3);
    const LASTS: Duration = Duration::from_secs(10);
    const GLANCE: Duration = Duration::from_millis(200);

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    enum Way {
        Still,
        /// The same, with a step more from the cable.
        StillWithMore,
        Breathing,
        /// A picture at every refresh of the screen.
        Racing,
        StillInLowLight,
        Resting,
        RestingInLowLight,
    }

    const WAYS: [Way; 7] = [
        Way::Still,
        Way::StillWithMore,
        Way::Breathing,
        Way::Racing,
        Way::StillInLowLight,
        Way::Resting,
        Way::RestingInLowLight,
    ];

    /// What was measured in one way: the battery's current, and the share of one processor.
    #[derive(Clone, Copy, Debug, Default)]
    struct Found {
        current: f64,
        work: f64,
    }

    struct Trial {
        screen: Screen,
        canvas: Canvas,
        view: View,
        painter: Painter,
        start: Instant,
        /// When to paint again.
        due: Option<Instant>,
    }

    fn number(folder: &str, name: &str) -> io::Result<f64> {
        let text = fs::read_to_string(format!("{folder}/{name}"))?;
        text.trim().parse().map_err(io::Error::other)
    }

    /// The processor time this program has used, in hundredths of a second.
    fn worked() -> io::Result<f64> {
        let stat = fs::read_to_string("/proc/self/stat")?;
        let numbers = stat.rsplit(')').next().unwrap_or_default().split(' ');
        let times = numbers.skip(12).take(2);
        Ok(times.filter_map(|text| text.parse::<f64>().ok()).sum())
    }

    fn mean(numbers: &[f64]) -> f64 {
        numbers.iter().sum::<f64>() / count(numbers)
    }

    fn count(numbers: &[f64]) -> f64 {
        f64::from(u32::try_from(numbers.len()).unwrap_or(1).max(1))
    }

    /// How far the mean of these may be off.
    fn error(numbers: &[f64]) -> f64 {
        let middle = mean(numbers);
        let squares = numbers.iter().map(|number| (number - middle).powi(2));
        let squares: Vec<_> = squares.collect();
        (mean(&squares) / (count(numbers) - 1.0).max(1.0)).sqrt()
    }

    impl Trial {
        fn set_up(&mut self, way: Way) -> io::Result<()> {
            let limit = if way == Way::StillWithMore {
                LIMIT + STEP
            } else {
                LIMIT
            };
            fs::write(
                format!("{CABLE}/input_current_limit"),
                format!("{:.0}", limit * 1000.0),
            )?;
            if matches!(way, Way::StillInLowLight | Way::RestingInLowLight) {
                backlight::dim()?;
            } else {
                backlight::restore()?;
            }
            let pace = if way == Way::Breathing {
                Pace::Moving
            } else {
                Pace::Still
            };
            self.painter = Painter::new(pace);
            self.due = Some(Instant::now());
            if matches!(way, Way::Resting | Way::RestingInLowLight) {
                self.due = None;
                let mut face = RestFace::default();
                face.look(1_798_122_600, Some(72), None);
                let view = face.view().ok_or(io::ErrorKind::NotFound)?;
                self.canvas.resting(view);
                self.screen.show(self.canvas.pixels())?;
            }
            Ok(())
        }

        fn paint(&mut self, way: Way) -> io::Result<()> {
            let now = self.start.elapsed();
            let shelf = Shelf::default();
            let next = self
                .painter
                .paint(&mut self.canvas, &self.view, &shelf, now);
            self.screen.show(self.canvas.pixels())?;
            self.due = if way == Way::Racing {
                Some(Instant::now())
            } else {
                next.map(|next| self.start + next)
            };
            Ok(())
        }

        /// Shows the menus in one way for this long.
        fn pass(&mut self, way: Way, end: Instant) -> io::Result<()> {
            while Instant::now() < end {
                if self.due.is_some_and(|due| due <= Instant::now()) {
                    self.paint(way)?;
                }
                let next = self.due.map_or(end, |due| due.min(end));
                thread::sleep(next.saturating_duration_since(Instant::now()));
            }
            Ok(())
        }

        fn measure(&mut self, way: Way) -> io::Result<Found> {
            self.set_up(way)?;
            let begin = Instant::now();
            self.pass(way, begin + SETTLES)?;
            let before = worked()?;
            let mut currents = Vec::new();
            while begin.elapsed() < LASTS {
                self.pass(way, Instant::now() + GLANCE)?;
                currents.push(number(BATTERY, "current_now")? / 1000.0);
            }
            Ok(Found {
                current: mean(&currents),
                work: (worked()? - before) / (LASTS - SETTLES).as_secs_f64(),
            })
        }
    }

    fn view() -> View {
        let row = |place: usize| ListRow::new(format!("Setting {place}"), "4 GB, 1/8 of the card");
        View {
            depth: 1,
            place: String::new(),
            header: Header {
                title: "Measuring".to_owned(),
                ..Header::default()
            },
            body: Body::Rows(RowsView {
                rows: (0..9).map(row).collect(),
                focus: 1,
                ..RowsView::default()
            }),
            hints: Vec::new(),
            battery: Some(72),
            signal: Some(3),
            is_linked: true,
            side: Side::default(),
            power: None,
        }
    }

    /// What each round found in one way.
    fn all(rounds: &[Vec<(Way, Found)>], way: Way) -> Vec<Found> {
        let found = rounds.iter().flatten().filter(|(other, _)| *other == way);
        found.map(|(_, found)| *found).collect()
    }

    fn report(rounds: &[Vec<(Way, Found)>], volts: f64) {
        let still = all(rounds, Way::Still);
        let less = |way| {
            let pairs = still.iter().zip(all(rounds, way));
            let less = pairs.map(|(still, other)| still.current - other.current);
            less.collect::<Vec<_>>()
        };
        let step = -mean(&less(Way::StillWithMore));
        println!("\n{STEP} mA more from the cable reads as {step:.0} mA more into the battery");
        println!("more than a still picture:     milliwatts   processor");
        for way in WAYS {
            // From what the sensor says to what the cable would have to give.
            let more: Vec<_> = less(way)
                .iter()
                .map(|less| less / step * STEP * volts)
                .collect();
            let work: Vec<_> = all(rounds, way).iter().map(|found| found.work).collect();
            let name = format!("{way:?}");
            let (more, off, work) = (mean(&more), error(&more), mean(&work));
            println!("{name:<28} {more:>6.0} ± {off:<4.0} {work:>8.1} %");
        }
    }

    pub(super) fn run() -> io::Result<()> {
        let rounds = std::env::args().nth(1).and_then(|text| text.parse().ok());
        let mut trial = Trial {
            screen: Screen::open()?,
            canvas: Canvas::default(),
            view: view(),
            painter: Painter::default(),
            start: Instant::now(),
            due: None,
        };
        let mut found = Vec::new();
        for round in 0..rounds.unwrap_or(4_usize) {
            // There and back, so that a battery that fills up favours none of them.
            let mut ways = WAYS;
            if !round.is_multiple_of(2) {
                ways.reverse();
            }
            let mut of_round = Vec::new();
            for way in ways {
                of_round.push((way, trial.measure(way)?));
            }
            println!("{round}: {of_round:.0?}");
            found.push(of_round);
        }
        trial.set_up(Way::Still)?;
        report(&found, number(CABLE, "voltage_now")? / 1e6);
        Ok(())
    }
}
