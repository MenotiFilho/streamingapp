//! What one machine, or all of them together, may ask of the wire server.
//!
//! The counts of one connection are in the server; these are the ones a new
//! connection does not start over (#460).

use std::collections::{HashMap, VecDeque};
use std::net::IpAddr;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

/// How many connections the Host holds at once.
///
/// A connection takes a thread. A phone holds one for as long as the page is up
/// and a handful for the moment the page loads.
pub const CONNECTIONS: usize = 64;

/// How many of them one IP address may hold, so that one machine cannot take
/// every place.
pub const CONNECTIONS_PER_ADDRESS: usize = 16;

/// How many wrong pairing codes, from anybody, change the code.
const WRONG_CODES: usize = 20;

/// How long a wrong code is counted for.
const WRONG_CODE_WINDOW: Duration = Duration::from_secs(10 * 60);

/// The wrong pairing codes of the last [`WRONG_CODE_WINDOW`].
#[derive(Default)]
pub(crate) struct WrongCodes(VecDeque<Instant>);

impl WrongCodes {
    /// Count one. Answers whether that is too many, and starts over if so.
    pub(crate) fn note(&mut self, now: Instant) -> bool {
        while self
            .0
            .front()
            .is_some_and(|&at| now.saturating_duration_since(at) >= WRONG_CODE_WINDOW)
        {
            self.0.pop_front();
        }
        self.0.push_back(now);
        let too_many = self.0.len() >= WRONG_CODES;
        if too_many {
            self.0.clear();
        }
        too_many
    }
}

/// The places a connection can take. A clone is the same places.
#[derive(Clone, Default)]
pub(crate) struct Places(Arc<Mutex<HashMap<IpAddr, usize>>>);

impl Places {
    /// A place for a connection from `address`, or nothing when there is none.
    pub(crate) fn take(&self, address: IpAddr) -> Option<Place> {
        let mut held = self.held();
        let all: usize = held.values().sum();
        let its_own = held.get(&address).copied().unwrap_or(0);
        if all >= CONNECTIONS || its_own >= CONNECTIONS_PER_ADDRESS {
            return None;
        }
        held.insert(address, its_own + 1);
        Some(Place {
            places: self.clone(),
            address,
        })
    }

    fn held(&self) -> MutexGuard<'_, HashMap<IpAddr, usize>> {
        // A panic never happens while it is held, and `Drop` must not add one.
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// One connection's place, given back when it is dropped, however its thread
/// ends.
pub(crate) struct Place {
    places: Places,
    address: IpAddr,
}

impl Drop for Place {
    fn drop(&mut self) {
        let mut held = self.places.held();
        if let Some(count) = held.get_mut(&self.address) {
            *count -= 1;
            if *count == 0 {
                held.remove(&self.address);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn address(last: u8) -> IpAddr {
        IpAddr::from([192, 168, 1, last])
    }

    #[test]
    fn the_twentieth_wrong_code_in_ten_minutes_is_too_many_and_starts_over() {
        let mut codes = WrongCodes::default();
        let start = Instant::now();
        for _ in 0..19 {
            assert!(!codes.note(start));
        }
        assert!(codes.note(start + Duration::from_secs(599)));
        assert!(
            !codes.note(start + Duration::from_secs(599)),
            "counted anew"
        );
    }

    #[test]
    fn a_wrong_code_stops_counting_after_ten_minutes() {
        let mut codes = WrongCodes::default();
        let start = Instant::now();
        let second = Duration::from_secs(1);
        assert!(!codes.note(start));
        for _ in 0..18 {
            assert!(!codes.note(start + second));
        }
        // The first has aged out, so this is the nineteenth.
        assert!(!codes.note(start + WRONG_CODE_WINDOW));
        assert!(codes.note(start + WRONG_CODE_WINDOW));
    }

    #[test]
    fn one_address_takes_no_more_than_its_share_and_all_no_more_than_the_ceiling() {
        let places = Places::default();
        let mut held = Vec::new();
        for machine in 0..4 {
            for _ in 0..CONNECTIONS_PER_ADDRESS {
                held.push(places.take(address(machine)).expect("a place"));
            }
            assert!(places.take(address(machine)).is_none(), "its own share");
        }
        assert_eq!(held.len(), CONNECTIONS);
        assert!(places.take(address(9)).is_none(), "no place for anybody");

        held.pop();
        assert!(places.take(address(9)).is_some());
    }

    #[test]
    fn a_thread_that_panics_gives_its_place_back() {
        let places = Places::default();
        let held: Vec<_> = (1..CONNECTIONS_PER_ADDRESS)
            .map(|_| places.take(address(1)))
            .collect();
        let place = places.take(address(1)).expect("the last place");

        let ended = std::thread::spawn(move || {
            let _place = place;
            panic!("a connection's thread fails");
        })
        .join();

        assert!(ended.is_err());
        assert!(places.take(address(1)).is_some());
        drop(held);
    }
}
