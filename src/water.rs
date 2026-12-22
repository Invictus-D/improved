use super::*;

#[derive(Clone, Debug, PartialEq)]
pub(super) struct WaterPlan {
    pub fixed: String,
    pub interval: i32,
    pub wake: String,
    pub sleep: String,
}

impl Default for WaterPlan {
    fn default() -> Self {
        Self {
            fixed: "07:00,12:00,17:00,22:00".into(),
            interval: 0,
            wake: "07:00".into(),
            sleep: "23:00".into(),
        }
    }
}

fn minutes(value: &str) -> Option<i32> {
    let clean = sanitize_custom_time(value);
    Some(clean.get(..2)?.parse::<i32>().ok()? * 60 + clean.get(3..)?.parse::<i32>().ok()?)
}
fn clock_time(m: i32) -> String {
    format!("{:02}:{:02}", m / 60, m % 60)
}

impl WaterPlan {
    pub fn awake(&self, minute: i32) -> bool {
        if self.interval == 0 {
            return true;
        }
        let (Some(start), Some(sleep)) = (minutes(&self.wake), minutes(&self.sleep)) else {
            return true;
        };
        (minute - start).rem_euclid(1440) < (sleep - start).rem_euclid(1440)
    }

    pub fn parse(fixed: &str, interval: i32, wake: &str, sleep: &str) -> Option<Self> {
        let times = fixed
            .split(',')
            .map(minutes)
            .collect::<Option<BTreeSet<_>>>()?;
        if times.len() != 4 || fixed.split(',').count() != 4 || !(0..=3).contains(&interval) {
            return None;
        }
        let wake = minutes(wake)?;
        let sleep = minutes(sleep)?;
        if wake == sleep {
            return None;
        }
        Some(Self {
            fixed: times
                .into_iter()
                .map(clock_time)
                .collect::<Vec<_>>()
                .join(","),
            interval,
            wake: clock_time(wake),
            sleep: clock_time(sleep),
        })
    }
    pub fn times(&self, extras: &[String]) -> Vec<String> {
        let mut times = BTreeSet::new();
        if self.interval <= 0 {
            times.extend(self.fixed.split(',').map(String::from));
            times.extend(extras.iter().cloned());
        } else {
            let (Some(start), Some(sleep)) = (minutes(&self.wake), minutes(&self.sleep)) else {
                return Vec::new();
            };
            let span = (sleep - start).rem_euclid(1440);
            for offset in (0..span).step_by((self.interval * 60) as usize) {
                times.insert(clock_time((start + offset) % 1440));
            }
            for extra in extras {
                if minutes(extra).is_some_and(|m| (m - start).rem_euclid(1440) < span) {
                    times.insert(extra.clone());
                }
            }
        }
        times.into_iter().collect()
    }
}
impl Habit {
    pub fn migrate_water(&mut self) -> Option<()> {
        // Before v5 each progress count represented a litre, unless explicitly labelled ml.
        if !self.details.unit.trim().eq_ignore_ascii_case("ml") {
            for v in self
                .progress
                .values_mut()
                .chain(self.rules.values_mut().map(|r| &mut r.target))
                .chain(std::iter::once(&mut self.target))
            {
                *v = v.checked_mul(1000)?;
            }
        }
        self.details.unit = "ml".into();
        Some(())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn custom_times_and_duplicates() {
        let plan = WaterPlan::parse("06:15, 11:30, 15:45, 21:00", 0, "07:00", "23:00").unwrap();
        assert_eq!(
            plan.times(&["11:30".into(), "12:30".into()]),
            ["06:15", "11:30", "12:30", "15:45", "21:00"]
        );
        assert!(WaterPlan::parse("07:00,07:00,12:00,22:00", 0, "07:00", "22:00").is_none());
        assert!(WaterPlan::parse("07:00,10:00,12:00,24:00", 0, "07:00", "22:00").is_none());
    }
    #[test]
    fn intervals_cross_midnight_and_exclude_sleep() {
        let mut plan = WaterPlan {
            interval: 2,
            wake: "21:30".into(),
            sleep: "05:30".into(),
            ..Default::default()
        };
        assert_eq!(
            plan.times(&["06:00".into(), "22:00".into()]),
            ["01:30", "03:30", "21:30", "22:00", "23:30"]
        );
        plan.interval = 1;
        assert_eq!(plan.times(&[]).len(), 8);
        plan.interval = 3;
        assert_eq!(plan.times(&[]), ["00:30", "03:30", "21:30"]);
    }
    #[test]
    fn invalid_fields_do_not_panic_and_trimmed_ml_skips_scaling() {
        let bad = WaterPlan {
            fixed: "07:00,12:00,17:00,22:00".into(),
            interval: 2,
            wake: "bad".into(),
            sleep: "23:00".into(),
        };
        assert!(bad.awake(600));
        assert!(bad.times(&[]).is_empty());

        let neg = WaterPlan {
            fixed: "07:00,12:00,17:00,22:00".into(),
            interval: -1,
            wake: "07:00".into(),
            sleep: "23:00".into(),
        };
        assert_eq!(neg.times(&[]).len(), 4);

        let mut h = Habit {
            id: 1,
            title: "Water".into(),
            category: 0,
            slot: 0,
            freq: 0,
            days_mask: 0x7f,
            target: 2500,
            custom_icon: -1,
            custom_time: "".into(),
            sort_order: 1,
            created: 1,
            water: true,
            sunday: false,
            progress: BTreeMap::from([(1, 500)]),
            skipped: BTreeSet::new(),
            rules: BTreeMap::new(),
            details: Details {
                unit: " ml ".into(),
                ..Default::default()
            },
        };
        assert!(h.migrate_water().is_some());
        assert_eq!(h.target, 2500);
        assert_eq!(h.progress.get(&1), Some(&500));
        assert_eq!(h.details.unit, "ml");
    }
}
