use super::*;
impl Habit {
    pub(super) fn status_on(&self, d: i64) -> i32 {
        self.details
            .status
            .range(..=d)
            .next_back()
            .map_or(0, |(_, s)| *s)
    }
    pub(super) fn period(&self, d: i64) -> (i64, i64, i32) {
        if self.at(d).freq == 5 {
            let (y, m, _) = format_epoch_day_parts(d);
            let first = days_from_civil(y, m, 1);
            (
                first,
                first + days_in_month(y, m) as i64 - 1,
                self.at(d).mask as i32,
            )
        } else {
            let first = self.week(d);
            (first, first + 6, 3)
        }
    }
    pub(super) fn quota_met(&self, d: i64) -> bool {
        matches!(self.at(d).freq, 2 | 5) && self.period_done(d, d) >= self.period(d).2
    }
    pub(super) fn period_done(&self, d: i64, through: i64) -> i32 {
        let (first, last, _) = self.period(d);
        let freq = self.at(d).freq;
        (first..=last.min(through))
            .filter(|&x| self.at(x).freq == freq && self.is_due_on(x) && self.is_completed_today(x))
            .count() as i32
    }
    pub(super) fn count_on(&self, day: i64) -> i32 {
        self.progress.get(&day).copied().unwrap_or(0)
    }

    pub(super) fn is_skipped_on(&self, day: i64) -> bool {
        self.skipped.contains(&day)
    }

    pub(super) fn rule(&self) -> Rule {
        Rule {
            freq: self.freq,
            mask: self.days_mask,
            target: self.target,
        }
    }
    pub(super) fn at(&self, d: i64) -> Rule {
        let base = self.rules.range(..=d).next_back();
        let mut rule = base.map_or_else(|| self.rule(), |(_, rule)| *rule);
        let since = base.map_or(self.created, |(&date, _)| date);
        if let Some((_, target)) = (since <= d)
            .then(|| self.details.planned_targets.range(since..=d).next_back())
            .flatten()
        {
            rule.target = *target;
        }
        rule
    }
    pub(super) fn is_completed_today(&self, d: i64) -> bool {
        self.count_on(d) >= self.at(d).target
    }
    pub(super) fn is_due_on(&self, d: i64) -> bool {
        let rule = self.at(d);
        d >= self.created
            && self.status_on(d) == 0
            && !self.is_skipped_on(d)
            && match rule.freq {
                4 => {
                    if rule.mask == 0 {
                        return false;
                    }
                    let anchor = self
                        .rules
                        .range(..=d)
                        .rev()
                        .take_while(|(_, r)| r.freq == 4 && r.mask == rule.mask)
                        .last()
                        .map_or(self.created, |(date, _)| *date);
                    (d - anchor).rem_euclid(rule.mask as i64) == 0
                }
                1 => weekday_mon_index(d) < 5,
                3 => rule.mask & (1 << weekday_mon_index(d)) != 0,
                _ => true,
            }
    }
    pub(super) fn week(&self, d: i64) -> i64 {
        d - (weekday_mon_index(d) as i64 + i64::from(self.sunday)) % 7
    }
    pub(super) fn weekly_done(&self, d: i64, end: i64) -> i32 {
        let start = self.week(d);
        (start..=(start + 6).min(end))
            .filter(|&x| self.at(x).freq == 2 && self.is_due_on(x) && self.is_completed_today(x))
            .count() as i32
    }
    pub(super) fn rate_counts(&self, start: i64, end: i64) -> (i32, i32) {
        if start > end {
            return (0, 0);
        }
        let (mut done, mut due) = (0, 0);
        let mut weeks: BTreeMap<(i64, i64), (i32, i32, i32)> = BTreeMap::new();
        for d in start.max(self.created)..=end {
            if !self.is_due_on(d) {
                continue;
            }
            let completed = i32::from(self.is_completed_today(d));
            if matches!(self.at(d).freq, 2 | 5) {
                let (first, last, quota) = self.period(d);
                let entry = weeks.entry((first, last)).or_insert((0, 0, quota));
                entry.0 += completed;
                entry.1 += 1;
                entry.2 = quota;
            } else {
                done += completed;
                due += 1;
            }
        }
        for (_, (c, n, quota)) in weeks {
            done += c.min(quota);
            due += n.min(quota);
        }
        (done, due)
    }
    pub(super) fn rate(&self, start: i64, end: i64) -> i32 {
        let (done, due) = self.rate_counts(start, end);
        calc_percent(done, due)
    }
    // A freeze belongs to the first missed due day of a month, even after a streak resets.
    pub(super) fn streaks(&self, start: i64, end: i64, freeze: bool) -> (i32, i32) {
        let (mut current, mut best, mut used) = (0, 0, None);
        let Some(&first) = self.progress.keys().next() else {
            return (0, 0);
        };
        for d in start.max(first).max(self.created)..=end {
            if !self.is_due_on(d) {
                continue;
            }
            if self.is_completed_today(d) {
                current += 1;
                best = best.max(current);
                continue;
            }
            if d == end
                || (matches!(self.at(d).freq, 2 | 5)
                    && (self.period(d).1 >= end || self.period_done(d, end) >= self.period(d).2))
            {
                continue;
            }
            let (y, m, _) = format_epoch_day_parts(d);
            if freeze && current > 0 && used != Some((y, m)) {
                used = Some((y, m))
            } else {
                current = 0
            }
        }
        (current, best)
    }
    #[cfg(test)]
    pub(super) fn current_streak(&self, today: i64) -> i32 {
        self.current_streak_with_freeze(today, true)
    }
    pub(super) fn current_streak_with_freeze(&self, today: i64, freeze: bool) -> i32 {
        self.streaks(self.created, today, freeze).0
    }
    pub(super) fn total_checkins(&self) -> usize {
        self.progress
            .keys()
            .filter(|&&d| self.is_completed_today(d))
            .count()
    }
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Rule {
    pub(super) freq: i32,
    pub(super) mask: u8,
    pub(super) target: i32,
}
pub(super) fn daily(habits: &[Habit], day: i64) -> (i32, i32) {
    habits
        .iter()
        .filter(|h| h.is_due_on(day))
        .fold((0, 0), |(done, due), h| {
            (done + i32::from(h.is_completed_today(day)), due + 1)
        })
}
