// Copyright (c) 2026 Fluffin. All rights reserved. See LICENSE.
use crate::{db::Db, error::*, events::Events, util::*};
use regex::Regex;
use rusqlite::params;
use serde::{Deserialize, Serialize};
use std::sync::{Arc, LazyLock};

const MOST: usize = 200;
const LONGEST: usize = 240;
const SHOWN: usize = 2400;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Memory {
    pub id: String,
    pub text: String,
    pub created_at: String,
}

pub struct Memories {
    db: Arc<Db>,
    events: Events,
}

static CALL: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)^(?:(?:hey|hi|ok|okay)?[\s,]*pombo[\s,!:]+)?(?:please[\s,]+|can you[\s,]+|could you[\s,]+|por favor[\s,]+|bitte[\s,]+)?").unwrap());
static ASKED: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)^(?:(?:remember|don't forget|do not forget|keep in mind)(?:\s+that\s+|\s*[:,]\s*|\s+(?:my|i|i'm|we|our)\b)|recuerda\s+que\s+|souviens-toi\s+que\s+|retiens\s+que\s+|merke?\s+dir(?:,\s*dass\s+|\s*[:,]\s*)|ricorda(?:ti)?\s+che\s+|lembra(?:-te)?\s+que\s+|lembre-se\s+(?:de\s+)?que\s+|(?:να\s+)?θυμ(?:ήσου|άσαι)\s+(?:ότι|πως)\s+)").unwrap()
});
static NAME: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)^(?:my name is|my name's|(?:you can |please )?call me|me llamo|mi nombre es|je m['’]appelle|ich hei(?:ß|ss)e|mein name ist|mi chiamo|(?:eu )?(?:me chamo|chamo-me)|(?:o )?meu nome é|με λένε|το όνομά μου είναι)\s+\S").unwrap()
});
static LIKES: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(concat!(
        r"(?i)^(?:i (?:really |absolutely |also |just )?(?:like|love|enjoy|prefer|hate|dislike|don['’]t like|do not like|can['’]t stand)|i live in|i work (?:as|at|for|in)|i study|i['’]m allergic to|i am allergic to|i speak|my (?:favou?rite [\p{L} ]{2,30}|birthday|job|hobby|wife|husband|partner|son|daughter|dog|cat|brother|sister) (?:is|are)",
        r"|me (?:gustan?|encantan?)|odio|prefiero|vivo en|trabajo (?:como|en)|soy alérgic[oa] a",
        r"|j['’]aime|j['’]adore|je déteste|je préfère|j['’]habite|je travaille|je suis allergique",
        r"|ich mag|ich liebe|ich hasse|ich wohne in|ich lebe in|ich arbeite (?:als|bei)|ich bin allergisch gegen",
        r"|mi (?:piace|piacciono)|adoro|preferisco|(?:vivo|abito) (?:a|in)|lavoro come|sono allergic[oa]",
        r"|(?:eu )?(?:gosto (?:de|do|da|dos|das)|odeio|prefiro|moro (?:em|no|na)|trabalho como|sou alérgic[oa])",
        r"|(?:μου|μ['’]) ?αρέσ(?:ει|ουν)|λατρεύω|μισώ|προτιμώ|μένω (?:στ|σε)|δουλεύω (?:ως|σε|στ)|είμαι αλλεργικ(?:ός|ή))",
        r"(?:\s|$|[\p{L}])"
    ))
    .unwrap()
});
static VAGUE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)^i (?:\S+ )?(?:like|love|enjoy|prefer|hate|dislike|don['’]t like|do not like)\s+(?:it|this|that|these|those|them|you|your|the (?:first|second|last|other|idea|way))\b").unwrap());

pub fn find(said: &str, asked_only: bool) -> Vec<String> {
    let whole = said.trim();
    let start = CALL.find(whole).map_or(0, |m| m.end());
    let body = &whole[start..];
    if let Some(m) = ASKED.find(body) {
        let own = Regex::new(r"(?i)\s(?:my|i|i'm|we|our)$").ok().and_then(|r| r.find(m.as_str()).map(|x| x.start()));
        let text = tidy(&body[own.unwrap_or(m.end())..]);
        return if text.is_empty() || body.ends_with('?') { vec![] } else { vec![text] };
    }
    if asked_only || whole.chars().count() > 600 {
        return vec![];
    }
    let mut out = vec![];
    for line in body.split(['\n', '!', '.', ';']).flat_map(|l| l.split(", and ")).map(str::trim) {
        let n = line.chars().count();
        if line.ends_with('?') || !(6..=140).contains(&n) || VAGUE.is_match(line) || !(NAME.is_match(line) || LIKES.is_match(line)) {
            continue;
        }
        out.push(tidy(line));
        if out.len() == 3 {
            break;
        }
    }
    out
}

fn tidy(s: &str) -> String {
    let t = s.split(|c: char| c.is_whitespace() || c.is_control()).filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" ");
    let t: String = t.trim_matches(|c: char| ",.!;: ".contains(c)).chars().take(LONGEST).collect();
    let mut c = t.chars();
    c.next().map(|f| f.to_uppercase().chain(c).collect()).unwrap_or_default()
}

impl Memories {
    pub fn new(db: Arc<Db>, events: Events) -> Self {
        Self { db, events }
    }
    pub fn list(&self) -> Result<Vec<Memory>> {
        let c = self.db.lock();
        let mut q = c.prepare("SELECT id,text,created_at FROM memories ORDER BY created_at DESC, rowid DESC")?;
        let v = q.query_map([], |r| Ok(Memory { id: r.get(0)?, text: r.get(1)?, created_at: r.get(2)? }))?.collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(v)
    }
    pub fn add(&self, text: &str) -> Result<Memory> {
        let text = tidy(text);
        if text.is_empty() {
            return Err(Error::Invalid("Write what Pombo should remember.".into()));
        }
        let have = self.list()?;
        if let Some(m) = have.iter().find(|m| m.text.to_lowercase() == text.to_lowercase()) {
            return Ok(m.clone());
        }
        if have.len() >= MOST {
            return Err(Error::Invalid(format!("Pombo already remembers {MOST} things. Delete some first.")));
        }
        let m = Memory { id: new_id(), text, created_at: now_iso() };
        {
            let c = self.db.lock();
            if NAME.is_match(&m.text) {
                for old in have.iter().filter(|o| NAME.is_match(&o.text)) {
                    c.execute("DELETE FROM memories WHERE id=?1", [&old.id])?;
                }
            }
            c.execute("INSERT INTO memories(id,text,created_at) VALUES(?1,?2,?3)", params![m.id, m.text, m.created_at])?;
        }
        self.changed();
        Ok(m)
    }
    pub fn learn(&self, said: &str, asked_only: bool) -> Result<Vec<Memory>> {
        let before = self.list()?;
        let mut new = vec![];
        for t in find(said, asked_only) {
            let m = self.add(&t)?;
            if !before.iter().any(|b| b.id == m.id) {
                new.push(m);
            }
        }
        if !new.is_empty() {
            self.events.emit("memories:learned", &new);
        }
        Ok(new)
    }
    pub fn remove(&self, id: &str) -> Result<()> {
        self.db.lock().execute("DELETE FROM memories WHERE id=?1", [id])?;
        self.changed();
        Ok(())
    }
    pub fn clear(&self) -> Result<usize> {
        let n = self.db.lock().execute("DELETE FROM memories", [])?;
        self.changed();
        Ok(n)
    }
    pub fn prompt(&self) -> String {
        let mut left = SHOWN;
        let mut lines: Vec<String> = self.list().unwrap_or_default().into_iter().map_while(|m| {
            left = left.checked_sub(m.text.len() + 3)?;
            Some(format!("- {}", m.text))
        }).collect();
        if lines.is_empty() {
            return String::new();
        }
        lines.reverse();
        format!("Things this person told you about themselves, in their own words:\n{}\nUse them when they help. Do not list them or bring them up without a reason.", lines.join("\n"))
    }
    fn changed(&self) {
        self.events.emit("memories:changed", &());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::events::NullSink;

    fn store() -> Memories {
        Memories::new(Arc::new(Db::open_in_memory().unwrap()), Events(Arc::new(NullSink)))
    }

    #[test]
    fn finds_what_people_say_about_themselves() {
        for (said, kept) in [
            ("Remember that my exam is on Friday.", "My exam is on Friday"),
            ("hey Pombo, please remember I park on level 3", "I park on level 3"),
            ("Hi! My name is Alex. How are you?", "My name is Alex"),
            ("I love chess", "I love chess"),
            ("My favourite food is lasagne!", "My favourite food is lasagne"),
            ("Me llamo Sofía", "Me llamo Sofía"),
            ("J'adore le jazz.", "J'adore le jazz"),
            ("Ich heiße Jonas", "Ich heiße Jonas"),
            ("Merk dir, dass ich um acht aufstehe", "Ich um acht aufstehe"),
            ("Mi piace il mare", "Mi piace il mare"),
            ("Gosto de música", "Gosto de música"),
            ("Με λένε Άννα", "Με λένε Άννα"),
            ("Μου αρέσει το σκάκι", "Μου αρέσει το σκάκι"),
            ("Θυμήσου ότι δουλεύω νύχτα", "Δουλεύω νύχτα"),
        ] {
            assert_eq!(find(said, false), [kept], "{said}");
        }
        for not in ["What is my name?", "Do you remember when we talked?", "remember to buy milk", "I like it", "I like that idea", "I'd like a poem", "Do I like tea?", "Write a story about a man who says hello", "Can you remember that?"] {
            assert!(find(not, false).is_empty(), "{not}: {:?}", find(not, false));
        }
        assert!(find("I love chess", true).is_empty() && find("Remember that I love chess", true).len() == 1);
        assert!(find(&format!("I love chess. {}", "long text ".repeat(80)), false).is_empty(), "pasted text is not about the person");
    }
    #[test]
    fn keeps_one_name_and_no_doubles() {
        let m = store();
        assert_eq!(m.prompt(), "");
        m.learn("My name is Alex. I love chess.", false).unwrap();
        assert!(m.learn("i love chess", false).unwrap().is_empty());
        assert_eq!(m.learn("Call me Sam", false).unwrap().len(), 1);
        let all: Vec<String> = m.list().unwrap().into_iter().map(|m| m.text).collect();
        assert_eq!(all, ["Call me Sam", "I love chess"]);
        assert!(m.prompt().contains("- I love chess\n- Call me Sam"));
        m.remove(&m.list().unwrap()[0].id).unwrap();
        assert_eq!(m.clear().unwrap(), 1);
        assert!(m.list().unwrap().is_empty() && m.add("  ").is_err());
    }
    #[test]
    fn the_prompt_stays_short() {
        let m = store();
        (0..60).for_each(|i| { m.add(&format!("Fact {i} {}", "x".repeat(150))).unwrap(); });
        let p = m.prompt();
        assert!(p.len() < SHOWN + 250 && p.contains("Fact 59") && !p.contains("Fact 0 "), "{}", p.len());
    }
}
