use chrono::{Datelike, Duration, NaiveDate, SecondsFormat, Utc};
use chrono_tz::Tz;
use serde_json::{Value, json};
use std::str::FromStr;

const DAY_ORDER: [&str; 5] = ["mon", "tue", "wed", "thu", "fri"];
const BREAKS: [(&str, &str); 2] = [("08:40", "09:00"), ("15:50", "16:10")];
const MORNING_GRID_START: i64 = 7 * 60;

pub fn now_iso() -> String {
    Utc::now().to_rfc3339_opts(SecondsFormat::Millis, true)
}

fn tz() -> Tz {
    std::env::var("APP_TIMEZONE")
        .ok()
        .and_then(|name| Tz::from_str(&name).ok())
        .unwrap_or(chrono_tz::America::Sao_Paulo)
}

fn windows(key: &str) -> &'static [(&'static str, &'static str)] {
    match key {
        "mon" => &[("08:00", "12:20"), ("13:20", "17:00")],
        "tue" => &[("09:20", "12:20"), ("13:20", "18:20")],
        "wed" => &[("08:00", "10:40"), ("13:20", "17:00")],
        "thu" => &[("09:20", "12:20"), ("13:20", "18:20")],
        _ => &[("08:00", "12:20"), ("13:20", "17:00")],
    }
}

fn day_label(key: &str) -> (&'static str, &'static str) {
    match key {
        "mon" => ("Segunda-feira", "Seg"),
        "tue" => ("Terça-feira", "Ter"),
        "wed" => ("Quarta-feira", "Qua"),
        "thu" => ("Quinta-feira", "Qui"),
        _ => ("Sexta-feira", "Sex"),
    }
}

pub fn to_minutes(time: &str) -> i64 {
    let mut parts = time.split(':').map(|p| p.parse::<i64>().unwrap_or(0));
    let hours = parts.next().unwrap_or(0);
    let minutes = parts.next().unwrap_or(0);
    hours * 60 + minutes
}

pub fn to_time(minutes: i64) -> String {
    format!("{:02}:{:02}", minutes / 60, minutes % 60)
}

fn split_windows(list: &[(&str, &str)]) -> Vec<(String, String)> {
    let mut segments = Vec::new();
    for (start, end) in list {
        let mut pieces = vec![(to_minutes(start), to_minutes(end))];
        for (break_start, break_end) in BREAKS {
            let b_start = to_minutes(break_start);
            let b_end = to_minutes(break_end);
            let mut next = Vec::new();
            for (piece_start, piece_end) in pieces {
                if b_end <= piece_start || b_start >= piece_end {
                    next.push((piece_start, piece_end));
                    continue;
                }
                if b_start > piece_start {
                    next.push((piece_start, b_start));
                }
                if b_end < piece_end {
                    next.push((b_end, piece_end));
                }
            }
            pieces = next;
        }
        for (piece_start, piece_end) in pieces {
            if piece_end > piece_start {
                segments.push((to_time(piece_start), to_time(piece_end)));
            }
        }
    }
    segments
}

fn make_grid_slots(anchor: i64, from: i64, to: i64) -> Vec<(String, String, i64)> {
    let mut slots = Vec::new();
    let mut block = anchor;
    while block < to {
        let start = block.max(from);
        let end = (block + 50).min(to);
        if end > start {
            slots.push((to_time(start), to_time(end), end - start));
        }
        block += 50;
    }
    slots
}

pub fn make_slots(key: &str) -> Vec<Value> {
    let mut slots = Vec::new();
    for (start, end) in windows(key) {
        let is_morning = to_minutes(start) < 12 * 60;
        for (segment_start, segment_end) in split_windows(&[(start, end)]) {
            let from = to_minutes(&segment_start);
            let to = to_minutes(&segment_end);
            if is_morning {
                let prior_break_end = BREAKS
                    .iter()
                    .map(|(_, end)| to_minutes(end))
                    .filter(|value| *value <= from)
                    .max();
                let anchor = prior_break_end.unwrap_or(MORNING_GRID_START);
                for (s, e, minutes) in make_grid_slots(anchor, from, to) {
                    slots.push(json!({ "start": s, "end": e, "minutes": minutes }));
                }
                continue;
            }
            let mut cursor = from;
            while cursor + 50 <= to {
                slots.push(json!({
                    "start": to_time(cursor),
                    "end": to_time(cursor + 50),
                    "minutes": 50
                }));
                cursor += 50;
            }
            let remaining = to - cursor;
            if remaining >= 40 {
                slots.push(json!({
                    "start": to_time(cursor),
                    "end": to_time(to),
                    "minutes": remaining
                }));
            }
        }
    }
    slots
}

pub fn today() -> String {
    Utc::now().with_timezone(&tz()).format("%Y-%m-%d").to_string()
}

fn today_date() -> NaiveDate {
    Utc::now().with_timezone(&tz()).date_naive()
}

pub fn weeks() -> Value {
    let today = today_date();
    let monday = today - Duration::days(today.weekday().num_days_from_monday() as i64);
    let mut out = Vec::new();
    for index in 0..4i64 {
        let week_start = monday + Duration::days(index * 7);
        let mut days = Vec::new();
        for (day_index, key) in DAY_ORDER.iter().enumerate() {
            let date = week_start + Duration::days(day_index as i64);
            let (label, short) = day_label(key);
            days.push(json!({
                "key": key,
                "date": date.format("%Y-%m-%d").to_string(),
                "label": label,
                "short": short,
                "weekStart": week_start.format("%Y-%m-%d").to_string(),
                "past": date < today
            }));
        }
        out.push(json!({
            "index": index,
            "start": week_start.format("%Y-%m-%d").to_string(),
            "end": (week_start + Duration::days(4)).format("%Y-%m-%d").to_string(),
            "label": if index == 0 { "Semana atual".to_string() } else { format!("Semana +{index}") },
            "days": days
        }));
    }
    Value::Array(out)
}

pub fn availability() -> Value {
    let mut map = serde_json::Map::new();
    for key in DAY_ORDER {
        let (label, short) = day_label(key);
        let window_list: Vec<Value> = windows(key)
            .iter()
            .map(|(start, end)| json!([start, end]))
            .collect();
        let segments: Vec<Value> = split_windows(windows(key))
            .into_iter()
            .map(|(start, end)| json!([start, end]))
            .collect();
        map.insert(
            key.to_string(),
            json!({
                "label": label,
                "short": short,
                "windows": window_list,
                "segments": segments,
                "slots": make_slots(key)
            }),
        );
    }
    Value::Object(map)
}

pub fn breaks() -> Value {
    Value::Array(
        BREAKS
            .iter()
            .map(|(start, end)| json!({ "start": start, "end": end }))
            .collect(),
    )
}

pub fn is_slot_in_past(date: &str, start: &str) -> bool {
    let today = today();
    if date < today.as_str() {
        return true;
    }
    if date > today.as_str() {
        return false;
    }
    let now = Utc::now().with_timezone(&tz());
    to_minutes(start) <= now.format("%H").to_string().parse::<i64>().unwrap_or(0) * 60
        + now.format("%M").to_string().parse::<i64>().unwrap_or(0)
}

pub fn zoned_date_key(value: &str) -> String {
    match chrono::DateTime::parse_from_rfc3339(value) {
        Ok(date) => date
            .with_timezone(&tz())
            .format("%Y-%m-%d")
            .to_string(),
        Err(_) => String::new(),
    }
}

pub fn zoned_time_label(value: &str) -> String {
    match chrono::DateTime::parse_from_rfc3339(value) {
        Ok(date) => date.with_timezone(&tz()).format("%H:%M").to_string(),
        Err(_) => "--:--".to_string(),
    }
}

pub fn parse_ms(value: &str) -> Option<i64> {
    chrono::DateTime::parse_from_rfc3339(value)
        .ok()
        .map(|date| date.timestamp_millis())
}

pub fn now_ms() -> i64 {
    Utc::now().timestamp_millis()
}
