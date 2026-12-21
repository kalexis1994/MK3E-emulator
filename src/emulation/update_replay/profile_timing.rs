//! Retrospective consistency check, restricted to post-transfer reconnects on this port.
//! Neither application code nor an image attribute enters the estimate.
use super::stm32g0_usb::Profile;
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

#[derive(Deserialize)]
struct Session {
    boots: Vec<Boot>,
}

#[derive(Deserialize)]
struct Boot {
    label: String,
    profile: Profile,
    disconnected_us: u64,
}

#[derive(Serialize)]
struct Interval {
    min_us: u64,
    max_us: u64,
    samples: usize,
}

impl Interval {
    fn from_samples(samples: &[Boot], profile: Profile) -> Result<Self> {
        let times = samples
            .iter()
            .filter(|b| b.profile == profile)
            .map(|b| b.disconnected_us);
        let min_us = times.clone().min().context("Missing profile calibration")?;
        let max_us = times.clone().max().context("Missing profile calibration")?;
        ensure!(min_us > 0, "Missing detach interval");
        Ok(Self {
            min_us,
            max_us,
            samples: times.count(),
        })
    }

    fn distance(&self, us: u64) -> u64 {
        us.abs_diff(us.clamp(self.min_us, self.max_us))
    }
}

struct Calibration {
    normal: Interval,
    update: Interval,
}

impl Calibration {
    fn from_sessions(data: &Value) -> Result<Self> {
        let sessions: Vec<Session> = serde_json::from_value(data["sessions"].clone())?;
        let samples: Vec<_> = sessions
            .into_iter()
            .flat_map(|s| s.boots)
            .filter(|b| b.label != "manual")
            .collect();
        ensure!(
            samples.len() == 7,
            "Expected the seven earlier post-transfer observations"
        );
        Ok(Self {
            normal: Interval::from_samples(&samples, Profile::Normal)?,
            update: Interval::from_samples(&samples, Profile::Update)?,
        })
    }

    fn nearest(&self, us: u64) -> Option<Profile> {
        use std::cmp::Ordering;
        match self.update.distance(us).cmp(&self.normal.distance(us)) {
            Ordering::Less => Some(Profile::Update),
            Ordering::Greater => Some(Profile::Normal),
            Ordering::Equal => None,
        }
    }
}

pub(super) fn compare_logo_pair(earlier: &Value, logo: &Value) -> Result<Value> {
    let calibration = Calibration::from_sessions(earlier)?;
    let mut comparisons = Vec::new();
    for key in ["trial", "recovery"] {
        let timing = &logo[key]["timing"];
        let us = timing["detached_us"]
            .as_u64()
            .context("Missing logo detach interval")?;
        ensure!(us > 0, "Invalid logo detach interval");
        let nearest = calibration.nearest(us);
        let observed: Profile = serde_json::from_value(timing["stage"].clone())?;
        let normal = calibration.normal.distance(us);
        let update = calibration.update.distance(us);
        comparisons.push(
            json!({"session":key, "detached_us":us, "nearest_profile":nearest,
            "observed_profile":observed, "matches":nearest==Some(observed),
            "inside_either_range":normal.min(update)==0,
            "distance_us":{"normal":normal,"update":update}}),
        );
    }
    Ok(
        json!({"normal":calibration.normal,"update":calibration.update,
        "logo_pair":comparisons,"method":"nearest_previous_detach_interval",
        "application_entry":null}),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ambiguous_intervals_have_no_preferred_profile() {
        let range = || Interval {
            min_us: 1,
            max_us: 10,
            samples: 2,
        };
        let model = Calibration {
            normal: range(),
            update: range(),
        };
        assert_eq!(model.nearest(4), None);
        assert_eq!(model.nearest(12), None);
    }
}
