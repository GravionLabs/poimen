//! The notes of the prompts the watches typed (#2586), kept in `server.json` until an app
//! acknowledges them or the cap drops them.

use poimen_protocol::PrWatchNote;
use serde::{Deserialize, Serialize};

/// At most this many are kept; the oldest go first.
const MAX_NOTES: usize = 100;

/// What `server.json` keeps of the notes.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Notes {
    /// The last `seq` given out; it survives the acknowledgement of every note.
    #[serde(default)]
    seq: u64,
    /// In the order of `seq`, newest last.
    #[serde(default)]
    list: Vec<PrWatchNote>,
}

impl Notes {
    pub(crate) fn is_unused(&self) -> bool {
        self.seq == 0 && self.list.is_empty()
    }

    /// Adds `note` with the next `seq`.
    pub(crate) fn add(&mut self, mut note: PrWatchNote) {
        self.seq += 1;
        note.seq = self.seq;
        self.list.push(note);
        let over = self.list.len().saturating_sub(MAX_NOTES);
        self.list.drain(..over);
    }

    /// Removes the notes up to `up_to`; `false` when there was none.
    pub(crate) fn ack(&mut self, up_to: u64) -> bool {
        let before = self.list.len();
        self.list.retain(|n| n.seq > up_to);
        self.list.len() != before
    }

    pub(crate) fn list(&self) -> &[PrWatchNote] {
        &self.list
    }
}

#[cfg(test)]
mod tests {
    use poimen_protocol::PrWatchEvent;

    use super::*;

    fn add(notes: &mut Notes, at_ms: u64) {
        notes.add(PrWatchNote {
            seq: 0,
            at_ms,
            space_id: "s1".into(),
            space_name: "s".into(),
            host: "github.com".into(),
            repo: "o/r".into(),
            number: 7,
            event: PrWatchEvent::Checks,
            terminal_id: "t1".into(),
        });
    }

    fn seqs(notes: &Notes) -> Vec<u64> {
        notes.list().iter().map(|n| n.seq).collect()
    }

    #[test]
    fn at_most_100_notes_are_kept_and_the_oldest_go_first() {
        let mut notes = Notes::default();
        for at in 1..=100 {
            add(&mut notes, at);
        }
        assert_eq!(notes.list().len(), 100);
        assert_eq!(notes.list()[0].seq, 1);
        add(&mut notes, 101);
        add(&mut notes, 102);
        assert_eq!(seqs(&notes), (3..=102).collect::<Vec<_>>());
    }

    #[test]
    fn an_acknowledgement_keeps_the_later_notes_and_no_seq_is_given_twice() {
        let mut notes = Notes::default();
        assert!(notes.is_unused());
        for at in 1..=3 {
            add(&mut notes, at);
        }
        assert!(notes.ack(2));
        assert_eq!(seqs(&notes), [3]);
        assert!(!notes.ack(2));
        assert!(notes.ack(3));
        assert!(!notes.is_unused(), "the last seq is kept");
        add(&mut notes, 4);
        assert_eq!(seqs(&notes), [4]);
    }
}
