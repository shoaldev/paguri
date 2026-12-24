//! One message for each time without a network, not one for each try (008, research R6).

use std::time::Duration;

use tokio::time::Instant;

use crate::Event;
use crate::sessions::{Run, Runner};

/// The seconds after waking, and a change of the network, are not worth a message.
const WORTH_SAYING: Duration = Duration::from_secs(60);

#[derive(Default)]
pub(crate) struct Outage {
    /// Not by the clock of the system: a sleep is no outage.
    since: Option<Instant>,
    told: bool,
}

impl Outage {
    /// A renewal could not reach AWS.
    pub(crate) fn found(&mut self) {
        self.since.get_or_insert_with(Instant::now);
    }

    /// One that nobody knows of begins anew.
    pub(crate) fn woke(&mut self) {
        if !self.told {
            self.since = None;
        }
    }
}

impl Runner {
    pub(crate) fn network_is_back(&mut self) {
        if std::mem::take(&mut self.outage).told {
            self.send(Event::NetworkBack);
        }
    }

    pub(crate) fn look_at_the_outage(&mut self) {
        let Some(since) = self.outage.since else {
            return;
        };
        let ends = self.runs.values().filter_map(Run::ends_at);
        match ends.min() {
            None => self.network_is_back(),
            Some(ends_at) if !self.outage.told && since.elapsed() >= WORTH_SAYING => {
                self.outage.told = true;
                self.send(Event::NoNetwork { ends_at });
            }
            Some(_) => {}
        }
    }
}
