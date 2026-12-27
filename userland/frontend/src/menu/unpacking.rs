//! Unpacking and removing games: what has to be asked first, and what it changes.

use super::make_room::{Purpose, limit_for};
use super::request::{JobId, Request, Storage, Task, Trouble, Unpacking};
use super::room::{Need, Plan};
use super::world::{Notice, Start, World, source_of};
use crate::consoles::Console;
use crate::library::unpacked::Unpacked;
use crate::library::{Game, GameId, Source};
use crate::saves::SaveState;
use crate::settings::{History, Topic};

/// Bytes a second that unpacking is expected to give until it has been measured.
const USUAL_SPEED: u64 = 6_000_000;
const SPEED: &str = "speed";

/// A disc of a game that somebody wants unpacked.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Want {
    pub(crate) game: GameId,
    /// The full name of the version. If another is unpacked, this takes its place.
    pub(crate) version: String,
    pub(crate) disc: u8,
    /// The save state to go on from once it is there, and whether to do that without being asked.
    pub(crate) save: Option<(SaveState, Start)>,
}

/// How far a disc that will be unpacked is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Stage {
    /// Others come first.
    Waiting,
    /// This many percent are done.
    Underway(u8),
}

/// A disc that is being unpacked, or waits for that.
#[derive(Clone, Debug)]
pub(crate) struct Job {
    pub(crate) id: JobId,
    pub(crate) want: Want,
    /// The bytes it will take.
    pub(crate) size: u64,
    /// The bytes that have to be unpacked, with those nobody wants.
    reach: u64,
    done: u64,
}

impl Job {
    pub(crate) fn percent(&self) -> u8 {
        let share = self.done.saturating_mul(100).checked_div(self.reach);
        u8::try_from(share.unwrap_or_default().min(99)).unwrap_or(99)
    }

    /// The bytes that have not been written yet.
    fn still_to_come(&self) -> u64 {
        let done = u64::from(self.percent()).saturating_mul(self.size / 100);
        self.size.saturating_sub(done)
    }
}

fn size_of(source: &Source) -> u64 {
    let member = source.member.as_ref();
    member.map_or(0, |member| member.size)
}

impl World {
    /// The disc of the version in use.
    pub(crate) fn want(&self, game: &Game, disc: u8) -> Option<Want> {
        let version = self.used_version(game)?.name.clone();
        Some(Want {
            game: game.id.clone(),
            version,
            disc,
            save: None,
        })
    }

    pub(crate) fn source_for(&self, want: &Want) -> Option<&Source> {
        let game = self.game(&want.game)?;
        let version = game.versions.get(game.version_named(&want.version)?)?;
        source_of(version, want.disc)
    }

    /// The bytes that a disc takes when it is unpacked.
    pub(crate) fn size_for(&self, want: &Want) -> u64 {
        self.source_for(want).map_or(0, size_of)
    }

    /// The unpacked version that this one would replace.
    pub(crate) fn replaced_by(&self, want: &Want) -> Option<&Unpacked> {
        let unpacked = self.storage.unpacked.get(&want.game)?;
        let version = self.game(&want.game)?.version_named(&want.version);
        (version != Some(unpacked.version)).then_some(unpacked)
    }

    /// What has to go before this fits.
    pub(crate) fn plan(&self, want: &Want) -> Plan {
        self.plan_within(want, self.storage.space.limit)
    }

    /// The same if unpacked games had this much room.
    pub(crate) fn plan_within(&self, want: &Want, limit: u64) -> Plan {
        let others = self.jobs.iter().filter(|job| job.want.game != want.game);
        let mut need = self.need(others, limit);
        need.keep.push(&want.game);
        need.bytes = self.size_for(want);
        if let Some(replaced) = self.replaced_by(want) {
            need.returned = replaced.size();
        } else if let Some(own) = self.storage.unpacked.get(&want.game) {
            let own = own.discs.iter().map(|(disc, size)| (*disc, *size));
            need.own = own.filter(|(disc, _)| *disc != want.disc).collect();
        }
        need.plan()
    }

    /// The same if every other game stopped unpacking.
    pub(crate) fn plan_alone(&self, want: &Want) -> Plan {
        let unpacked = self.storage.unpacked.get(&want.game);
        let mut need = self.need(std::iter::empty(), self.storage.space.limit);
        need.keep.push(&want.game);
        need.bytes = self.size_for(want);
        let replaced = self.replaced_by(want).or(unpacked);
        need.returned = replaced.map_or(0, Unpacked::size);
        need.plan()
    }

    /// What has to go if unpacked games had only this much room.
    pub(crate) fn plan_to_shrink(&self, limit: u64) -> Plan {
        self.need(self.jobs.iter(), limit).plan()
    }

    /// Every other unpacked game, in the order they would go for this.
    pub(crate) fn clearing_order(&self, purpose: &Purpose) -> Vec<GameId> {
        match purpose {
            Purpose::Unpack(want) => {
                let mut need = self.need(self.jobs.iter(), self.storage.space.limit);
                need.keep.push(&want.game);
                need.order()
            }
            Purpose::Share(share) => {
                let limit = limit_for(self, *share);
                self.need(self.jobs.iter(), limit).order()
            }
        }
    }

    fn need<'a>(&'a self, jobs: impl Iterator<Item = &'a Job> + Clone, limit: u64) -> Need<'a> {
        let mut space = self.storage.space;
        space.limit = limit;
        Need {
            unpacked: &self.storage.unpacked,
            plays: &self.storage.plays,
            space,
            promised: jobs
                .clone()
                .fold(0, |sum, job| job.size.saturating_add(sum)),
            bytes: 0,
            keep: jobs.map(|job| &job.want.game).collect(),
            own: Vec::new(),
            returned: 0,
        }
    }

    /// Unpacks this once it is its turn, after everything in the plan has gone. The user has agreed to that.
    pub(crate) fn unpack(&mut self, want: Want) {
        let plan = self.plan(&want);
        let Some((console, source)) = self.game(&want.game).zip(self.source_for(&want)) else {
            return;
        };
        let (console, source) = (console.console, source.clone());
        if !plan.fits {
            self.troubles.insert(want.game, Trouble::NoRoom);
            return;
        }
        self.stop(&want.game);
        self.make_way(&want, &plan);
        let task = self.add_job(want, console, source);
        self.requests.push(Request::Unpack(Box::new(task)));
        self.look_at_storage();
    }

    fn add_job(&mut self, want: Want, console: &'static Console, source: Source) -> Task {
        let to_come = self.jobs.iter().map(Job::still_to_come);
        let to_come = to_come.fold(0, u64::saturating_add);
        self.last_job = JobId(self.last_job.0.wrapping_add(1));
        let size = size_of(&source);
        self.jobs.push(Job {
            id: self.last_job,
            size,
            reach: source.member.as_ref().map_or(1, |member| member.reach),
            done: 0,
            want: want.clone(),
        });
        Task {
            job: self.last_job,
            console,
            bytes: size.saturating_add(to_come),
            source,
            game: want.game,
            version: want.version,
            disc: want.disc,
            keep: self.storage.unpacked.keys().cloned().collect(),
        }
    }

    fn make_way(&mut self, want: &Want, plan: &Plan) {
        for game in &plan.games {
            self.remove(game, None);
        }
        for disc in &plan.discs {
            self.remove(&want.game, Some(*disc));
        }
        if self.replaced_by(want).is_some() {
            self.remove(&want.game, None);
        }
        self.troubles.remove(&want.game);
        self.dismiss(&want.game);
        self.set_disc(&want.game, want.disc);
    }

    /// Removes an unpacked game, or one disc of it. The last disc takes the game with it.
    pub(crate) fn remove(&mut self, game: &GameId, disc: Option<u8>) {
        let Some(unpacked) = self.storage.unpacked.get_mut(game) else {
            return;
        };
        let before = unpacked.size();
        match disc {
            Some(disc) => drop(unpacked.discs.remove(&disc)),
            None => unpacked.discs.clear(),
        }
        let freed = before.saturating_sub(unpacked.size());
        let left = unpacked.discs.keys().next_back().copied();
        let space = &mut self.storage.space;
        space.free = space.free.saturating_add(freed);
        let disc = disc.filter(|_| left.is_some());
        let game = game.clone();
        if let Some(left) = left {
            self.play_another_disc(&game, left);
        } else {
            self.storage.unpacked.remove(&game);
            self.settings.put_first(History::Cleared, game.as_str());
            self.dismiss(&game);
        }
        self.requests.push(Request::Remove { game, disc });
        self.look_at_storage();
    }

    /// If the disc to play has just gone, one that is still there takes its place.
    fn play_another_disc(&mut self, id: &GameId, left: u8) {
        let library = self.library.clone();
        if let Some(game) = library.game(id)
            && !self.has_disc(game, self.disc_of(game).0)
        {
            self.set_disc(id, left);
        }
    }

    /// Stops unpacking a game. Its other discs stay.
    pub(crate) fn stop(&mut self, game: &GameId) {
        let Some(place) = self.jobs.iter().position(|job| job.want.game == *game) else {
            return;
        };
        let job = self.jobs.remove(place);
        self.requests.push(Request::Stop(job.id));
        if let Some(left) = self.unpacked_discs(game).last() {
            self.play_another_disc(game, *left);
        }
    }

    /// Asks for the truth, now that something will change. Answers to earlier questions no longer count.
    fn look_at_storage(&mut self) {
        let number = self.storage.number.wrapping_add(1);
        self.storage.number = number;
        let is_look = |request: &Request| matches!(request, Request::LookAtStorage(_));
        self.requests.retain(|request| !is_look(request));
        self.requests.push(Request::LookAtStorage(number));
    }

    pub(crate) fn storage_seen(&mut self, storage: Storage) {
        if storage.number == self.storage.number {
            self.storage = storage;
        }
    }

    pub(crate) fn progressed(&mut self, id: JobId, bytes: u64) {
        if let Some(job) = self.jobs.iter_mut().find(|job| job.id == id) {
            job.done = bytes.min(job.reach);
        }
    }

    /// Takes in that a job ended. Gives what was wanted, unless it had been stopped.
    pub(crate) fn job_ended(
        &mut self,
        id: JobId,
        result: Result<Unpacking, Trouble>,
    ) -> Option<Want> {
        let place = self.jobs.iter().position(|job| job.id == id)?;
        let job = self.jobs.remove(place);
        match result {
            Ok(Unpacking(took)) => self.unpacked(&job, took),
            Err(Trouble::Cancelled) => return None,
            Err(trouble) => {
                self.notice = Some(Notice::Failed(job.want.game.clone()));
                self.troubles.insert(job.want.game.clone(), trouble);
            }
        }
        self.look_at_storage();
        Some(job.want)
    }

    fn unpacked(&mut self, job: &Job, took: u64) {
        let Want {
            game,
            version,
            disc,
            ..
        } = &job.want;
        let named = |game: &Game| game.version_named(version);
        let Some(version) = self.game(game).and_then(named) else {
            return;
        };
        let new = || Unpacked::new(version, []);
        let unpacked = self.storage.unpacked.entry(game.clone());
        let unpacked = unpacked.or_insert_with(new);
        unpacked.discs.insert(*disc, job.size);
        self.settings.put_first(History::Recent, game.as_str());
        self.settings.take_off(History::Cleared, game.as_str());
        self.notice = Some(Notice::Ready(game.clone(), *disc));
        self.troubles.remove(game);
        if let Some(speed) = job.reach.saturating_mul(1000).checked_div(took) {
            let speed = self.speed().saturating_mul(2).saturating_add(speed) / 3;
            let speed = speed.max(1).to_string();
            self.settings.set(Topic::Setting, SPEED, &speed);
        }
    }

    fn speed(&self) -> u64 {
        let speed = self.settings.get(Topic::Setting, SPEED);
        let speed = speed.and_then(|speed| speed.parse().ok());
        speed.filter(|speed| *speed > 0).unwrap_or(USUAL_SPEED)
    }

    /// How many seconds a disc takes to unpack.
    pub(crate) fn seconds_for(&self, want: &Want) -> u64 {
        let member = self
            .source_for(want)
            .and_then(|source| source.member.as_ref());
        let reach = member.map_or(0, |member| member.reach);
        reach.checked_div(self.speed()).unwrap_or_default()
    }

    /// The same with everything that comes before it, if it was asked for now.
    pub(crate) fn seconds_until_ready(&self, want: &Want) -> u64 {
        let others = self.jobs.iter().filter(|job| job.want.game != want.game);
        self.seconds_for_all(others)
            .saturating_add(self.seconds_for(want))
    }

    /// How many seconds it will take until a job is done, with those before it.
    pub(crate) fn seconds_left(&self, job: &Job) -> u64 {
        let place = self.jobs.iter().position(|other| other.id == job.id);
        let before = self.jobs.iter().take(place.unwrap_or_default());
        self.seconds_for_all(before.chain([job]))
    }

    fn seconds_for_all<'a>(&self, jobs: impl Iterator<Item = &'a Job>) -> u64 {
        let left = jobs.map(|job| job.reach.saturating_sub(job.done));
        let left = left.fold(0, u64::saturating_add);
        left.checked_div(self.speed()).unwrap_or_default()
    }

    /// Jobs are done in order, one at a time.
    pub(crate) fn stage(&self, job: &Job) -> Stage {
        match self.jobs.first() {
            Some(first) if first.id == job.id => Stage::Underway(job.percent()),
            _ => Stage::Waiting,
        }
    }

    /// Says how far a job is. `disc` names the disc if the game has several, and starts with a space.
    pub(crate) fn stage_text(&self, job: &Job, disc: &str) -> String {
        match self.stage(job) {
            Stage::Waiting => format!("Waiting to unpack{disc}"),
            Stage::Underway(percent) => format!("Unpacking{disc}, {percent}%"),
        }
    }
}
