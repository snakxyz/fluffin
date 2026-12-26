// Copyright (c) 2026 Fluffin. All rights reserved. See LICENSE.
use crate::{db::Db, error::*, events::Events, util::*};
use chrono::{DateTime, Local, Months, SubsecRound, Utc};
use rusqlite::{params, Row};
use serde::{Deserialize, Serialize};
use std::sync::Arc;

const MOST: i64 = 500;

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Reminder {
    pub id: String,
    pub text: String,
    pub at: DateTime<Utc>,
    pub repeat: Repeat,
    pub ringing: bool,
}
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Repeat {
    #[default]
    Never,
    Daily,
    Weekly,
    Monthly,
}
impl Repeat {
    fn name(self) -> &'static str {
        match self {
            Self::Never => "never",
            Self::Daily => "daily",
            Self::Weekly => "weekly",
            Self::Monthly => "monthly",
        }
    }
    fn read(s: &str) -> Self {
        match s {
            "daily" => Self::Daily,
            "weekly" => Self::Weekly,
            "monthly" => Self::Monthly,
            _ => Self::Never,
        }
    }
    pub fn next(self, at: DateTime<Utc>, now: DateTime<Utc>) -> Option<DateTime<Utc>> {
        if self == Self::Never {
            return None;
        }
        let first = at.with_timezone(&Local).naive_local();
        let gone = (now - at).num_days().max(0) as u64;
        let start = match self { Self::Daily => gone, Self::Weekly => gone / 7, _ => gone / 32 };
        (start..start + 40).find_map(|n| {
            let day = match self {
                Self::Daily => first.checked_add_days(chrono::Days::new(n)),
                Self::Weekly => first.checked_add_days(chrono::Days::new(n * 7)),
                _ => first.checked_add_months(Months::new(n as u32)),
            }?;
            let t = day.and_local_timezone(Local).earliest().or_else(|| (day + chrono::Duration::hours(1)).and_local_timezone(Local).earliest())?.with_timezone(&Utc);
            (t > now).then_some(t)
        })
    }
}

pub struct Reminders {
    db: Arc<Db>,
    events: Events,
}

const COLS: &str = "id,text,at,repeat,ringing";
fn row(r: &Row) -> rusqlite::Result<Reminder> {
    Ok(Reminder { id: r.get(0)?, text: r.get(1)?, at: DateTime::from_timestamp(r.get(2)?, 0).unwrap_or_default(), repeat: Repeat::read(&r.get::<_, String>(3)?), ringing: r.get(4)? })
}

impl Reminders {
    pub fn new(db: Arc<Db>, events: Events) -> Self {
        Self { db, events }
    }
    pub fn list(&self) -> Result<Vec<Reminder>> {
        let c = self.db.lock();
        let mut q = c.prepare(&format!("SELECT {COLS} FROM reminders ORDER BY at"))?;
        let v = q.query_map([], row)?.collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(v)
    }
    fn get(&self, id: &str) -> Result<Reminder> {
        self.db.lock().query_row(&format!("SELECT {COLS} FROM reminders WHERE id=?1"), [id], row).map_err(|_| Error::NotFound("That reminder no longer exists.".into()))
    }
    pub fn add(&self, text: &str, at: DateTime<Utc>, repeat: Repeat) -> Result<Reminder> {
        let text: String = text.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(300).collect();
        let now = Utc::now();
        if text.is_empty() {
            return Err(Error::Invalid("Write what to remind you of.".into()));
        }
        if at <= now || at > now + chrono::Duration::days(3660) {
            return Err(Error::Invalid("Choose a time in the future, within ten years.".into()));
        }
        let r = Reminder { id: new_id(), text, at: at.trunc_subsecs(0), repeat, ringing: false };
        {
            let c = self.db.lock();
            if c.query_row("SELECT COUNT(*) FROM reminders", [], |r| r.get::<_, i64>(0))? >= MOST {
                return Err(Error::Invalid("There are too many reminders. Remove some first.".into()));
            }
            c.execute("INSERT INTO reminders(id,text,at,repeat,ringing) VALUES(?1,?2,?3,?4,0)", params![r.id, r.text, r.at.timestamp(), r.repeat.name()])?;
        }
        self.changed();
        Ok(r)
    }
    pub fn remove(&self, id: &str) -> Result<()> {
        self.db.lock().execute("DELETE FROM reminders WHERE id=?1", [id])?;
        self.changed();
        Ok(())
    }
    pub fn done(&self, id: &str) -> Result<()> {
        let r = self.get(id)?;
        match r.repeat.next(r.at, Utc::now()) {
            Some(t) => {
                self.db.lock().execute("UPDATE reminders SET at=?2, ringing=0 WHERE id=?1", params![id, t.timestamp()])?;
            }
            None => {
                self.db.lock().execute("DELETE FROM reminders WHERE id=?1", [id])?;
            }
        }
        self.changed();
        Ok(())
    }
    pub fn later(&self, id: &str, minutes: u32) -> Result<()> {
        let r = self.get(id)?;
        let at = Utc::now() + chrono::Duration::minutes(minutes.clamp(1, 1440) as i64);
        if r.repeat == Repeat::Never {
            self.db.lock().execute("UPDATE reminders SET at=?2, ringing=0 WHERE id=?1", params![id, at.timestamp()])?;
            self.changed();
            return Ok(());
        }
        self.done(id)?;
        self.add(&r.text, at, Repeat::Never).map(|_| ())
    }
    fn changed(&self) {
        self.events.emit("reminders:changed", &());
    }

    pub fn ring(&self, now: DateTime<Utc>) -> Result<Vec<Reminder>> {
        let due: Vec<Reminder> = self.list()?.into_iter().filter(|r| !r.ringing && r.at <= now).map(|r| Reminder { ringing: true, ..r }).collect();
        for r in &due {
            self.db.lock().execute("UPDATE reminders SET ringing=1 WHERE id=?1", [&r.id])?;
            let missed = now - r.at > chrono::Duration::minutes(2);
            self.events.notify(if missed { "Missed reminder" } else { "Reminder" }, &r.text);
        }
        if !due.is_empty() {
            self.changed();
            self.events.emit("reminders:ring", &due);
        }
        Ok(due)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::events::NullSink;
    use chrono::Duration;

    fn new() -> Reminders {
        Reminders::new(Arc::new(Db::open_in_memory().unwrap()), Events(Arc::new(NullSink)))
    }
    #[test]
    fn a_reminder_rings_once_and_goes_when_done() {
        let r = new();
        let now = Utc::now();
        let a = r.add("  call\n mom ", now + Duration::minutes(5), Repeat::Never).unwrap();
        assert_eq!(a.text, "call mom");
        assert!(r.ring(now).unwrap().is_empty());
        assert_eq!(r.ring(now + Duration::minutes(6)).unwrap().len(), 1);
        assert!(r.ring(now + Duration::minutes(7)).unwrap().is_empty());
        assert!(r.list().unwrap()[0].ringing);
        r.later(&a.id, 10).unwrap();
        assert!(!r.list().unwrap()[0].ringing);
        r.done(&a.id).unwrap();
        assert!(r.list().unwrap().is_empty() && r.done(&a.id).is_err());
    }
    #[test]
    fn repeating_ones_keep_their_time_and_skip_what_was_missed() {
        let at = Utc::now() - Duration::days(3) - Duration::hours(1);
        let next = Repeat::Daily.next(at, Utc::now()).unwrap();
        assert!(next > Utc::now() && next <= Utc::now() + Duration::hours(25));
        let clock = |t: DateTime<Utc>| t.with_timezone(&Local).format("%H:%M").to_string();
        assert_eq!(clock(next), clock(at));
        assert!(Repeat::Weekly.next(at, Utc::now()).unwrap() > Utc::now() + Duration::days(3));
        let m = Repeat::Monthly.next(at - Duration::days(400), Utc::now()).unwrap();
        assert!(m > Utc::now() && m < Utc::now() + Duration::days(32));
        assert!(Repeat::Never.next(at, Utc::now()).is_none());
        let r = new();
        let a = r.add("water", Utc::now() + Duration::seconds(5), Repeat::Daily).unwrap();
        r.ring(Utc::now() + Duration::seconds(10)).unwrap();
        r.later(&a.id, 10).unwrap();
        assert_eq!(r.list().unwrap().len(), 2);
    }
    #[test]
    fn the_past_and_empty_ones_are_refused() {
        let r = new();
        assert!(r.add("x", Utc::now() - Duration::minutes(1), Repeat::Never).is_err());
        assert!(r.add("  ", Utc::now() + Duration::minutes(1), Repeat::Never).is_err());
    }
}
