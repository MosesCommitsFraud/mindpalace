//! One round of syncing: send what is new here, fetch what is new there, tidy up at the gateway now and then.

use crate::client::{Link, LinkError};
use crate::proto::{MAX_BATCH, MAX_SNAPSHOT};
use mindpalace_sync::seal::Kind;
use mindpalace_sync::{Change, PalaceKey};

/// The app's side: owns the replica and stores it. `receive` has to be on disk before it returns.
pub trait Side: Send + Sync {
    fn cursor(&self) -> u64;
    /// Up to `max` own changes, oldest first.
    fn outbox(&self, max: usize) -> Vec<Change>;
    fn confirm(&self, n: usize);
    fn receive(&self, changes: Vec<Change>, cursor: u64);
    fn everything(&self) -> Vec<Change>;
    /// Whose palace it is, see [`mindpalace_sync::Replica::owner`].
    fn owner(&self) -> String;
    /// The gateway has less than it once had (an older backup): send everything again.
    fn start_over(&self);
}

/// Once this much lies loose at the gateway, a device packs it together.
const PACK_AT: u64 = 200;

fn wrong_key() -> LinkError {
    LinkError::Key(tr!("Die Daten im Gateway lassen sich mit dem Schlüssel dieses Geräts nicht öffnen. Bitte neu koppeln.", "The data at the gateway can't be opened with this device's key. Please pair again.").into())
}

/// Small enough for one message, whatever the changes contain.
async fn push(link: &Link, key: &PalaceKey, side: &dyn Side) -> Result<(), LinkError> {
    let mut max = 4000;
    loop {
        let out = side.outbox(max);
        if out.is_empty() {
            return Ok(());
        }
        let data = key.seal(Kind::Changes, &out);
        if data.len() > MAX_BATCH && out.len() > 1 {
            max = out.len().div_ceil(2);
            continue;
        }
        let seq = link.push(data).await?;
        side.confirm(out.len());
        // nothing of others in between: no need to fetch the own changes again
        if seq == side.cursor() + 1 {
            side.receive(vec![], seq);
        }
    }
}

pub async fn round(link: &Link, key: &PalaceKey, side: &dyn Side) -> Result<(), LinkError> {
    let loose = loop {
        let got = link.pull(side.cursor()).await?;
        if got.latest < side.cursor() {
            side.start_over();
            continue;
        }
        if let Some(s) = got.snapshot {
            side.receive(key.open(Kind::Snapshot, &s.data).ok_or_else(wrong_key)?, s.seq);
        }
        for b in got.batches {
            side.receive(key.open(Kind::Changes, &b.data).ok_or_else(wrong_key)?, b.seq);
        }
        if side.cursor() >= got.latest {
            break got.loose;
        }
    };
    push(link, key, side).await?;
    if loose >= PACK_AT && side.outbox(1).is_empty() {
        let upto = side.cursor();
        let data = key.seal(Kind::Snapshot, &side.everything());
        if data.len() <= MAX_SNAPSHOT {
            link.snapshot(upto, data).await?;
        }
    }
    link.introduce(side.owner()).await
}
