//! Vimsottari periods read straight from the chart file: the timeline and the daily
//! Today note (plan E1, E2). No AI call, no cost.
//!
//! Two layouts exist, both read into the same list:
//! ```text
//! older (public sample):  VIM|MD:Me 1987-11-03 07:11,Ke 2004-11-02 15:43,…>2107-11-05 01:30
//!                         VIM|Me/Ke:Ke 1990-03-28 07:26,Ve 1990-04-18 11:42,…>1991-03-25 12:50
//!                           (main starts; then per sub-period its smaller periods' starts)
//! current (customer):     VIM|Ra:1979-07-26 08:55:39>1997-07-25 23:45:14
//!                         VIM|Ra/Ju:…>…   VIM|Ra/Ju/Sa:…>…   (each row: lineage, start>end)
//! ```

use serde::Serialize;

pub const LORDS: &[(&str, &str)] = &[("Ke", "Ketu"), ("Ve", "Venus"), ("Su", "Sun"), ("Mo", "Moon"), ("Ma", "Mars"), ("Ra", "Rahu"), ("Ju", "Jupiter"), ("Sa", "Saturn"), ("Me", "Mercury")];

pub fn name(code: &str) -> &str {
    LORDS.iter().find(|(c, _)| *c == code).map(|(_, n)| *n).unwrap_or(code)
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Period {
    /// Lineage codes: ["Ve"] main period, ["Ve","Sa"] sub-period, ["Ve","Sa","Ma"] smaller period.
    pub lords: Vec<String>,
    /// "YYYY-MM-DD HH:MM", in the birth time zone as printed in the file.
    pub start: String,
    pub end: String,
}

impl Period {
    pub fn level(&self) -> usize {
        self.lords.len()
    }
    pub fn lord(&self) -> &str {
        self.lords.last().map(String::as_str).unwrap_or("")
    }
    fn contains(&self, at: &str) -> bool {
        self.start.as_str() <= at && at < self.end.as_str()
    }
}

/// "1979-07-26 08:55:39" or "1987-11-03 07:11" → "1979-07-26 08:55"
fn stamp(s: &str) -> Option<String> {
    let s = s.trim();
    let (d, t) = s.split_once(' ')?;
    let ok = d.len() == 10 && d.as_bytes()[4] == b'-' && t.len() >= 5 && t.as_bytes()[2] == b':';
    ok.then(|| format!("{d} {}", &t[..5]))
}

/// "Me 1987-11-03 07:11" → ("Me", "1987-11-03 07:11")
fn entry(s: &str) -> Option<(String, String)> {
    let (lord, rest) = s.trim().split_once(' ')?;
    Some((lord.to_string(), stamp(rest)?))
}

fn valid_lords(l: &[String]) -> bool {
    !l.is_empty() && l.len() <= 3 && l.iter().all(|c| LORDS.iter().any(|(k, _)| k == c))
}

/// Every period in the file, main → sub → smaller, sorted by level then start.
pub fn periods(text: &str) -> Vec<Period> {
    let mut out: Vec<Period> = Vec::new();
    for line in text.lines() {
        let Some(row) = line.strip_prefix("VIM|") else { continue };
        let Some((head, body)) = row.split_once(':') else { continue };
        if head == "MD" {
            // Older layout: main-period starts, the last one closed by ">end".
            let (list, close) = body.rsplit_once('>').unwrap_or((body, ""));
            let starts: Vec<(String, String)> = list.split(',').filter_map(entry).collect();
            let close = stamp(close);
            for (i, (lord, start)) in starts.iter().enumerate() {
                let end = starts.get(i + 1).map(|(_, s)| s.clone()).or_else(|| close.clone());
                if let Some(end) = end {
                    out.push(Period { lords: vec![lord.clone()], start: start.clone(), end });
                }
            }
            continue;
        }
        let lords: Vec<String> = head.split('/').map(String::from).collect();
        if !valid_lords(&lords) {
            continue;
        }
        let (list, close) = match body.rsplit_once('>') {
            Some(x) => x,
            None => continue,
        };
        let Some(close) = stamp(close) else { continue };
        if let Some(start) = stamp(list) {
            // Current layout: one period per row.
            out.push(Period { lords, start, end: close });
        } else if lords.len() == 2 {
            // Older layout: this sub-period's smaller periods; the sub-period itself starts at the first.
            let parts: Vec<(String, String)> = list.split(',').filter_map(entry).collect();
            if let Some((_, first)) = parts.first() {
                out.push(Period { lords: lords.clone(), start: first.clone(), end: close.clone() });
            }
            for (i, (lord, start)) in parts.iter().enumerate() {
                let end = parts.get(i + 1).map(|(_, s)| s.clone()).unwrap_or_else(|| close.clone());
                let mut l = lords.clone();
                l.push(lord.clone());
                out.push(Period { lords: l, start: start.clone(), end });
            }
        }
    }
    out.sort_by(|a, b| a.level().cmp(&b.level()).then(a.start.cmp(&b.start)));
    out.dedup();
    out
}

/// The periods running at `at` ("YYYY-MM-DD HH:MM"), main first.
pub fn running<'a>(all: &'a [Period], at: &str) -> Vec<&'a Period> {
    (1..=3).filter_map(|lvl| all.iter().find(|p| p.level() == lvl && p.contains(at))).collect()
}

fn days_between(a: &str, b: &str) -> Option<i64> {
    let d = |s: &str| chrono::NaiveDate::parse_from_str(s.get(..10)?, "%Y-%m-%d").ok();
    Some((d(b)? - d(a)?).num_days())
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Today {
    pub date: String,
    pub main: Option<Period>,
    pub sub: Option<Period>,
    pub smaller: Option<Period>,
    pub days_into_sub: Option<i64>,
    pub days_left_in_sub: Option<i64>,
    /// Periods starting within the next 7 days (any level).
    pub starting_soon: Vec<Period>,
    /// The next sub-period after the running one.
    pub next_sub: Option<Period>,
}

pub fn today(all: &[Period], date: &str) -> Today {
    let at = format!("{date} 12:00");
    let run = running(all, &at);
    let get = |lvl: usize| run.iter().find(|p| p.level() == lvl).map(|p| (*p).clone());
    let (main, sub, smaller) = (get(1), get(2), get(3));
    let week = chrono::NaiveDate::parse_from_str(date, "%Y-%m-%d").ok().map(|d| (d + chrono::Duration::days(7)).format("%Y-%m-%d 23:59").to_string());
    let starting_soon = match &week {
        Some(w) => all.iter().filter(|p| p.start.as_str() > at.as_str() && p.start.as_str() <= w.as_str()).cloned().collect(),
        None => vec![],
    };
    let next_sub = sub.as_ref().and_then(|s| all.iter().find(|p| p.level() == 2 && p.start == s.end).cloned());
    Today {
        date: date.to_string(),
        days_into_sub: sub.as_ref().and_then(|s| days_between(&s.start, date)),
        days_left_in_sub: sub.as_ref().and_then(|s| days_between(date, &s.end)),
        main,
        sub,
        smaller,
        starting_soon,
        next_sub,
    }
}

fn month(s: &str) -> String {
    let date = s.get(..10).unwrap_or(s);
    chrono::NaiveDate::parse_from_str(date, "%Y-%m-%d").map(|d| d.format("%-d %b %Y").to_string()).unwrap_or_else(|_| date.to_string())
}

fn span(p: &Period) -> String {
    format!("{} to {}", month(&p.start), month(&p.end))
}

/// The Today note written into the vault each day (plan E2). Plain English; the app shows it too.
pub fn today_note(t: &Today) -> String {
    let mut out = format!("# Today, {}\n\nFrom your chart file's Vimsottari periods. No AI was used for this note.\n\n", month(&t.date));
    match (&t.main, &t.sub) {
        (Some(m), Some(s)) => {
            out.push_str(&format!("- **Main period:** {} ({})\n", name(m.lord()), span(m)));
            out.push_str(&format!("- **Sub-period:** {} ({})", name(s.lord()), span(s)));
            if let (Some(into), Some(left)) = (t.days_into_sub, t.days_left_in_sub) {
                out.push_str(&format!(", day {} of {}", into + 1, into + left));
            }
            out.push('\n');
            if let Some(p) = &t.smaller {
                out.push_str(&format!("- **Smaller period:** {} ({})\n", name(p.lord()), span(p)));
            }
            if let Some(n) = &t.next_sub {
                out.push_str(&format!("- **Next sub-period:** {} from {}\n", name(n.lord()), month(&n.start)));
            }
        }
        _ => out.push_str("The file has no Vimsottari period for today's date.\n"),
    }
    if !t.starting_soon.is_empty() {
        out.push_str("\n## Starting this week\n\n");
        for p in &t.starting_soon {
            let what = match p.level() { 1 => "main period", 2 => "sub-period", _ => "smaller period" };
            out.push_str(&format!("- {}: {} {}\n", month(&p.start), name(p.lord()), what));
        }
    }
    out
}

/// The question a tap on a period fills in (plan E1).
pub fn question_for(p: &Period) -> String {
    match p.level() {
        1 => format!("What does my {} main period ({}) mean for me?", name(p.lord()), span(p)),
        2 => format!("What does my {} sub-period within the {} main period ({}) mean for me?", name(p.lord()), name(&p.lords[0]), span(p)),
        _ => format!("What does the {} smaller period ({}) bring for me?", name(p.lord()), span(p)),
    }
}
