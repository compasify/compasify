pub const INITIAL_RANK: &str = "0|hzzzzz:";
const PREFIX: &str = "0|";
const SUFFIX: &str = ":";
const DEFAULT_WIDTH: usize = 6;
pub const MAX_RANK_BODY_LEN: usize = 64;
const MAX_FIXED_RANK: u64 = 25 * 26_u64.pow(5) - 1;
const AFTER_STEP: u64 = 1000;

fn decode_fixed(body: &str) -> Option<u64> {
    if body.is_empty() || body.len() > DEFAULT_WIDTH {
        return None;
    }
    let mut val = 0_u64;
    for i in 0..DEFAULT_WIDTH {
        let digit = body.as_bytes().get(i).map_or(0, |&b| char_to_val(b)) as u64;
        val = val * 26 + digit;
    }
    Some(val)
}

fn encode_fixed(val: u64) -> String {
    let mut chars = ['a'; DEFAULT_WIDTH];
    let mut rem = val;
    for idx in (0..DEFAULT_WIDTH).rev() {
        chars[idx] = val_to_char((rem % 26) as u8);
        rem /= 26;
    }
    if chars[DEFAULT_WIDTH - 1] == 'a' {
        chars[DEFAULT_WIDTH - 1] = 'b';
    }
    chars.into_iter().collect()
}

fn strip_rank(rank: &str) -> &str {
    let s = rank.strip_prefix(PREFIX).unwrap_or(rank);
    s.strip_suffix(SUFFIX).unwrap_or(s)
}

fn format_rank(body: &str) -> String {
    format!("{PREFIX}{body}{SUFFIX}")
}

fn char_to_val(c: u8) -> u8 {
    match c {
        b'a'..=b'z' => c - b'a',
        b'A'..=b'Z' => c - b'A',
        // Map legacy digits safely into the lower range if encountered
        b'0'..=b'9' => 0,
        _ => 13,
    }
}

fn val_to_char(v: u8) -> char {
    let clamped = v.min(25);
    (b'a' + clamped) as char
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RankNeedsRebalance;

/// Computes a rank strictly between `prev` and `next` (`prev < mid < next`).
/// Returns `Err(RankNeedsRebalance)` when `prev >= next` (equal or inverted bounds)
/// so callers can trigger project-wide rank rebalancing.
pub fn try_between(prev: Option<&str>, next: Option<&str>) -> Result<String, RankNeedsRebalance> {
    match (prev, next) {
        (None, None) => Ok(INITIAL_RANK.to_owned()),
        (Some(p), None) => Ok(after(p)),
        (None, Some(n)) => Ok(before(n)),
        (Some(p), Some(n)) => {
            let pb = strip_rank(p);
            let nb = strip_rank(n);
            if pb >= nb {
                return Err(RankNeedsRebalance);
            }
            let body = between_bodies(pb, nb);
            Ok(format_rank(&body))
        }
    }
}

/// Computes a rank strictly between `prev` and `next` (`prev < mid < next`).
/// Uses lowercase letters `a..=z` and guarantees the body never ends with `'a'`
/// so lexicographical comparison holds in both C and Unicode collations.
pub fn between(prev: Option<&str>, next: Option<&str>) -> String {
    match try_between(prev, next) {
        Ok(rank) => rank,
        Err(RankNeedsRebalance) => match (prev, next) {
            (Some(p), Some(n)) if strip_rank(p) == strip_rank(n) => format_rank(strip_rank(n)),
            (_, Some(n)) => before(n),
            (Some(p), None) => after(p),
            (None, None) => INITIAL_RANK.to_owned(),
        },
    }
}

pub fn before(rank: &str) -> String {
    let body = strip_rank(rank);
    if body.is_empty() {
        return format_rank("dzzzzz");
    }
    let min_anchor = "a".repeat(body.len().max(DEFAULT_WIDTH));
    if body <= min_anchor.as_str() {
        return format_rank(&format!("{}n", "a".repeat(body.len() + 1)));
    }
    let mid = between_bodies("aaaaaa", body);
    format_rank(&mid)
}

pub fn after(rank: &str) -> String {
    let body = strip_rank(rank);
    if body.is_empty() {
        return format_rank("mzzzzz");
    }
    if let Some(current) = decode_fixed(body)
        && let Some(next_val) = current.checked_add(AFTER_STEP)
        && next_val < MAX_FIXED_RANK
    {
        let candidate = encode_fixed(next_val);
        if candidate.as_str() > body {
            return format_rank(&candidate);
        }
    }
    let max_anchor = "z".repeat(body.len().max(DEFAULT_WIDTH));
    if body >= max_anchor.as_str() {
        return format_rank(&format!("{body}n"));
    }
    let mid = between_bodies(body, &max_anchor);
    format_rank(&mid)
}

pub fn needs_rebalance(rank: &str) -> bool {
    strip_rank(rank).len() >= MAX_RANK_BODY_LEN
}

/// Generates `count` evenly spaced LexoRank strings in strictly ascending order.
pub fn rebalance(count: usize) -> Vec<String> {
    if count == 0 {
        return Vec::new();
    }
    if count == 1 {
        return vec![INITIAL_RANK.to_owned()];
    }

    // Use 6-digit base-26 space from "bzzzzz" (~1*26^5) to "yzzzzz" (~25*26^5)
    let start: u64 = 26_u64.pow(5);
    let end: u64 = 25 * 26_u64.pow(5);
    let step = ((end - start) / (count as u64 + 1)).max(1);

    let mut ranks = Vec::with_capacity(count);
    for i in 1..=count {
        let mut val = start + (i as u64) * step;
        if val >= end {
            val = end - 1;
        }
        let mut chars = ['a'; DEFAULT_WIDTH];
        let mut rem = val;
        for idx in (0..DEFAULT_WIDTH).rev() {
            chars[idx] = val_to_char((rem % 26) as u8);
            rem /= 26;
        }
        if chars[DEFAULT_WIDTH - 1] == 'a' {
            chars[DEFAULT_WIDTH - 1] = 'n';
        }
        let body: String = chars.into_iter().collect();
        ranks.push(format_rank(&body));
    }
    ranks
}

fn between_bodies(a: &str, b: &str) -> String {
    let ab = a.as_bytes();
    let bb = b.as_bytes();
    let max_len = ab.len().max(bb.len());
    let mut result = String::with_capacity(max_len + 2);

    for i in 0..max_len {
        let av = if i < ab.len() { char_to_val(ab[i]) } else { 0 };
        let bv = if i < bb.len() { char_to_val(bb[i]) } else { 25 };

        if av == bv {
            result.push(val_to_char(av));
            continue;
        }

        if bv > av + 1 {
            let mid = av + (bv - av) / 2;
            result.push(val_to_char(mid));
            // Ensure result never ends on 'a' (mid >= 1 here since bv > av + 1 >= 2 or av >= 0 & bv >= 2 -> mid >= 1)
            return result;
        }

        // Adjacent values (bv == av + 1): take av, then find midpoint in the tail of `a` vs 26
        result.push(val_to_char(av));
        let mut j = i + 1;
        loop {
            let tail_a = if j < ab.len() { char_to_val(ab[j]) } else { 0 };
            if tail_a < 24 {
                let mid_tail = tail_a + (26 - tail_a) / 2;
                let ch = val_to_char(mid_tail.max(1));
                result.push(ch);
                return result;
            }
            // tail_a is 24 ('y') or 25 ('z'), keep pushing and descend
            result.push(val_to_char(tail_a));
            j += 1;
        }
    }

    // Fallback when `a` is a strict prefix of `b` where trailing digits are 'a'
    result.push('n');
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn between_maintains_strict_order_over_many_insertions() {
        let mut low = INITIAL_RANK.to_owned();
        let high = after(&low);
        assert!(low < high, "{low} < {high}");

        for _ in 0..40 {
            let mid = between(Some(&low), Some(&high));
            assert!(low < mid, "expected {low} < {mid}");
            assert!(mid < high, "expected {mid} < {high}");
            low = mid;
        }
    }

    #[test]
    fn before_and_after_maintain_order() {
        let mut cur = INITIAL_RANK.to_owned();
        for _ in 0..20 {
            let prev = before(&cur);
            assert!(prev < cur, "{prev} < {cur}");
            cur = prev;
        }

        let mut tail = INITIAL_RANK.to_owned();
        for _ in 0..2000 {
            let next = after(&tail);
            assert!(tail < next, "{tail} < {next}");
            assert!(!needs_rebalance(&next), "rank grew unexpectedly: {next}");
            tail = next;
        }
    }

    #[test]
    fn rebalance_produces_strictly_ascending_short_ranks() {
        let ranks = rebalance(250);
        assert_eq!(ranks.len(), 250);
        for pair in ranks.windows(2) {
            assert!(pair[0] < pair[1], "{} < {}", pair[0], pair[1]);
            assert!(!needs_rebalance(&pair[0]));
        }
    }

    #[test]
    fn try_between_rejects_equal_or_inverted_bounds() {
        assert_eq!(
            try_between(Some("0|hzzzzz:"), Some("0|hzzzzz:")),
            Err(RankNeedsRebalance)
        );
        assert_eq!(
            try_between(Some("0|mzzzzz:"), Some("0|hzzzzz:")),
            Err(RankNeedsRebalance)
        );
        assert!(between(Some("0|mzzzzz:"), Some("0|hzzzzz:")).as_str() < "0|hzzzzz:");
    }
}
