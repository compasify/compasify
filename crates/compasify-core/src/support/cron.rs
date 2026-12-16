pub fn is_valid_cron_expression(expr: &str) -> bool {
    let lower = expr.trim().to_ascii_lowercase();
    let normalized = match lower.as_str() {
        "@hourly" => "0 * * * *",
        "@daily" | "@midnight" => "0 0 * * *",
        "@weekly" => "0 0 * * 0",
        "@monthly" => "0 0 1 * *",
        other => other,
    };

    let parts: Vec<&str> = normalized.split_whitespace().collect();
    if parts.len() != 5 {
        return false;
    }

    is_valid_cron_field(parts[0], 0, 59)
        && is_valid_cron_field(parts[1], 0, 23)
        && is_valid_cron_field(parts[2], 1, 31)
        && is_valid_cron_field(parts[3], 1, 12)
        && is_valid_cron_field(parts[4], 0, 7)
}

fn is_valid_cron_field(spec: &str, min: i32, max: i32) -> bool {
    if spec.trim().is_empty() {
        return false;
    }
    for part in spec.split(',') {
        let part = part.trim();
        if part.is_empty() {
            return false;
        }
        if part == "*" {
            continue;
        }
        if let Some((range_str, step_str)) = part.split_once('/') {
            let Ok(step) = step_str.parse::<i32>() else {
                return false;
            };
            if step <= 0 {
                return false;
            }
            if range_str == "*" {
                continue;
            }
            if let Some((a, b)) = range_str.split_once('-') {
                let (Ok(sa), Ok(sb)) = (a.parse::<i32>(), b.parse::<i32>()) else {
                    return false;
                };
                if sa < min || sb > max || sa > sb {
                    return false;
                }
            } else if let Ok(sa) = range_str.parse::<i32>() {
                if sa < min || sa > max {
                    return false;
                }
            } else {
                return false;
            }
        } else if let Some((a, b)) = part.split_once('-') {
            let (Ok(sa), Ok(sb)) = (a.parse::<i32>(), b.parse::<i32>()) else {
                return false;
            };
            if sa < min || sb > max || sa > sb {
                return false;
            }
        } else if let Ok(v) = part.parse::<i32>() {
            if v < min || v > max {
                return false;
            }
        } else {
            return false;
        }
    }
    true
}

pub fn cron_matches_timestamp(expr: &str, dt: &laravel::time::ZonedDateTime) -> bool {
    if !is_valid_cron_expression(expr) {
        return false;
    }

    let lower = expr.trim().to_ascii_lowercase();
    let normalized = match lower.as_str() {
        "@hourly" => "0 * * * *",
        "@daily" | "@midnight" => "0 0 * * *",
        "@weekly" => "0 0 * * 0",
        "@monthly" => "0 0 1 * *",
        other => other,
    };

    let parts: Vec<&str> = normalized.split_whitespace().collect();
    if parts.len() != 5 {
        return false;
    }

    let minute = dt.minute() as i32;
    let hour = dt.hour() as i32;
    let day = dt.day() as i32;
    let month = dt.month() as i32;
    let weekday = dt.weekday().to_sunday_zero_offset() as i32;

    field_matches(parts[0], minute, 0, 59)
        && field_matches(parts[1], hour, 0, 23)
        && field_matches(parts[2], day, 1, 31)
        && field_matches(parts[3], month, 1, 12)
        && field_matches(parts[4], weekday, 0, 6)
}

fn field_matches(spec: &str, value: i32, min: i32, max: i32) -> bool {
    for part in spec.split(',') {
        let part = part.trim();
        if part == "*" {
            return true;
        }
        if let Some((range_str, step_str)) = part.split_once('/') {
            let Ok(step) = step_str.parse::<i32>() else {
                continue;
            };
            if step <= 0 {
                continue;
            }
            let (start, end) = if range_str == "*" {
                (min, max)
            } else if let Some((a, b)) = range_str.split_once('-') {
                let (Ok(sa), Ok(sb)) = (a.parse::<i32>(), b.parse::<i32>()) else {
                    continue;
                };
                (sa, sb)
            } else if let Ok(sa) = range_str.parse::<i32>() {
                (sa, max)
            } else {
                continue;
            };
            if value >= start && value <= end && (value - start) % step == 0 {
                return true;
            }
        } else if let Some((a, b)) = part.split_once('-') {
            if let (Ok(sa), Ok(sb)) = (a.parse::<i32>(), b.parse::<i32>())
                && value >= sa
                && value <= sb
            {
                return true;
            }
        } else if let Ok(v) = part.parse::<i32>() {
            // Allow Sunday as 0 or 7 in day-of-week
            if v == value || (min == 0 && max == 6 && v == 7 && value == 0) {
                return true;
            }
        }
    }
    false
}
