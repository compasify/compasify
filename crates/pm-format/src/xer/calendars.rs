use super::{Row, clean, invalid};
use crate::{
    Result,
    core::{
        CalendarUid, Project, TaskUid, TimeOfDay, Week, Weekday,
        calendar::{Calendar, CalendarKind, DayHours, DayRule, DaySetting, TimeRange},
    },
};
use std::{
    collections::{BTreeMap, BTreeSet},
    fmt::Write,
};

// P6 serializes Sunday through Saturday as numbered groups inside DaysOfWeek.
// Some exporters insert DEL/whitespace between the groups, others use compact rows.
fn group<'a>(text: &'a str, marker: &str) -> Option<&'a str> {
    let (_, rest) = text.split_once(marker)?;
    let mut depth = 1usize;
    for (i, byte) in rest.bytes().enumerate() {
        match byte {
            b'(' => depth += 1,
            b')' => depth -= 1,
            _ => continue,
        }
        if depth == 0 {
            return rest.get(..i);
        }
    }
    None
}

fn clock(s: &str) -> Option<TimeOfDay> {
    let (h, m) = s.split_once(':')?;
    TimeOfDay::hm(h.parse().ok()?, m.parse().ok()?).ok()
}

fn weekly(data: &str) -> Option<Week<DaySetting>> {
    let days = group(data, "DaysOfWeek()(")?;
    let mut week = Week::from_fn(|_| DaySetting::NonWorking);
    let mut any = false;
    for (i, day) in Weekday::ALL.into_iter().enumerate() {
        let body = group(days, &format!("(0||{}()(", i + 1))?;
        let mut ranges = Vec::new();
        for item in body.split("(s|").skip(1) {
            let (start, end) = item.split_once(')')?.0.split_once("|f|")?;
            ranges.push(TimeRange::new(clock(start)?, clock(end)?).ok()?);
        }
        if !ranges.is_empty() {
            *week.get_mut(day) = DaySetting::Working(DayHours::new(ranges).ok()?);
            any = true;
        } else if !body.trim_matches([' ', '\x7f']).is_empty() {
            return None;
        }
    }
    any.then_some(week)
}

pub(super) fn read(row: &Row<'_, '_>, project: &mut Project) -> Result<Option<CalendarUid>> {
    let Some(week) = row.get("clndr_data").and_then(weekly) else {
        return Ok(None);
    };
    for existing in project.calendars.iter() {
        if let CalendarKind::Base { week: w } = existing.kind()
            && w == &week
        {
            return Ok(Some(existing.uid()));
        }
    }
    if project.calendars.len() >= 128 {
        return Err(invalid("too many activity calendars"));
    }
    let uid = CalendarUid::new(project.calendars.len() as u32 + 1);
    let calendar = Calendar::new_base(uid, row.get("clndr_name").unwrap_or("Imported").to_owned(), week);
    project.calendars.push(calendar).map_err(invalid)?;
    Ok(Some(uid))
}

pub(super) fn has_exceptions(row: &Row<'_, '_>) -> bool {
    row.get("clndr_data")
        .and_then(|s| group(s, "Exceptions()("))
        .is_some_and(|s| !s.trim_matches([' ', '\x7f']).is_empty())
}

pub(super) fn write(project: &Project, activities: &BTreeMap<TaskUid, usize>, out: &mut String) -> Result<()> {
    let mut ids = BTreeSet::from([project.calendar]);
    ids.extend(
        project
            .tasks
            .iter()
            .filter(|t| activities.contains_key(&t.uid()))
            .filter_map(|t| t.calendar),
    );
    out.push_str("%T\tCALENDAR\r\n%F\tclndr_id\tdefault_flag\tclndr_name\tproj_id\tclndr_type\tclndr_data\r\n");
    for id in ids {
        let calendar = project
            .calendars
            .get(id)
            .ok_or_else(|| invalid("unknown activity calendar"))?;
        let flattened;
        let week = match calendar.kind() {
            CalendarKind::Base { week } => week,
            CalendarKind::Derived { base, week } => {
                let Some(CalendarKind::Base { week: inherited }) = project.calendars.get(*base).map(Calendar::kind)
                else {
                    return Err(invalid("unknown base calendar"));
                };
                flattened = Week::from_fn(|day| match week.get(day) {
                    DayRule::Inherit => inherited.get(day).clone(),
                    DayRule::NonWorking => DaySetting::NonWorking,
                    DayRule::Working(hours) => DaySetting::Working(hours.clone()),
                });
                &flattened
            }
        };
        let flag = if id == project.calendar { "Y" } else { "N" };
        let _ = write!(
            out,
            "%R\t{}\t{flag}\t{}\t1\tCA_Project\t(0||CalendarData()((0||DaysOfWeek()(",
            id.get(),
            clean(&calendar.name)
        );
        for (i, day) in Weekday::ALL.into_iter().enumerate() {
            let _ = write!(out, "(0||{}()(", i + 1);
            if let DaySetting::Working(hours) = week.get(day) {
                for (index, range) in hours.ranges().iter().enumerate() {
                    let _ = write!(out, "(0||{index}(s|{}|f|{})())", range.from(), range.to());
                }
            }
            out.push_str("))");
        }
        out.push_str("))(0||Exceptions()())))\r\n");
    }
    Ok(())
}
