use sdrmm_device::{DeviceError, check_stream_settings};
use sdrmm_wire::{Capabilities, DeviceSettings, ExtraValue, GainValue, any_range_holds};

use crate::{
    api::Rsa,
    caps::{GAIN, INPUT, PREAMP, bandwidth_for, reference_for_gain},
    link::{Link, Pause},
};

const RATE_MATCH_HZ: f64 = 1.0;

/// Refuses what the analyser cannot take before anything reaches it.
pub fn validate(delta: &DeviceSettings, caps: &Capabilities) -> Result<(), DeviceError> {
    check_stream_settings(delta, caps)?;
    if let Some(hz) = delta.center_hz
        && !any_range_holds(&caps.freq_ranges, hz)
    {
        return Err(DeviceError::Unsupported(format!(
            "center_hz {hz} is outside the tuner range"
        )));
    }
    if let Some(rate) = delta.sample_rate
        && !caps
            .sample_rates
            .iter()
            .any(|offered| (offered - rate).abs() < RATE_MATCH_HZ)
    {
        return Err(DeviceError::Unsupported(format!(
            "sample_rate {rate} is not one of the IQ stream's rates"
        )));
    }
    refuse_absent(delta)?;
    if let Some(antenna) = &delta.antenna
        && antenna != INPUT
    {
        return Err(DeviceError::Unsupported(format!("antenna {antenna}")));
    }
    for gain in &delta.gains {
        let stage = caps
            .stage(&gain.stage)
            .ok_or_else(|| DeviceError::Unsupported(format!("gain stage {}", gain.stage)))?;
        if !stage.range.holds(gain.value_db) {
            return Err(DeviceError::Unsupported(format!(
                "{} gain {} dB is outside {}..{} dB",
                gain.stage, gain.value_db, stage.range.min, stage.range.max
            )));
        }
    }
    for extra in &delta.extra {
        validate_extra(extra, caps)?;
    }
    Ok(())
}

fn validate_extra(extra: &ExtraValue, caps: &Capabilities) -> Result<(), DeviceError> {
    if !caps.extra.iter().any(|known| known.name() == extra.name) {
        return Err(DeviceError::Unsupported(format!(
            "{}: not a setting of this analyser",
            extra.name
        )));
    }
    if extra.value.as_bool().is_none() {
        return Err(DeviceError::Unsupported(format!(
            "{}: {} is not on or off",
            extra.name, extra.value
        )));
    }
    Ok(())
}

fn refuse_absent(delta: &DeviceSettings) -> Result<(), DeviceError> {
    let refused = if delta.bandwidth.is_some() {
        Some("bandwidth: the rate sets the filter")
    } else if delta.bias_tee == Some(true) {
        Some("bias_tee: the analyser has none")
    } else if delta.ppm.is_some() {
        Some("ppm: the analyser corrects its own clock")
    } else if delta.agc.as_ref().is_some_and(|agc| agc.on) {
        Some("agc: the analyser has none")
    } else {
        None
    };
    refused.map_or(Ok(()), |reason| {
        Err(DeviceError::Unsupported(reason.to_string()))
    })
}

/// What of `delta` differs from `current`, so a setting sent again does not pause the stream.
#[must_use]
pub fn changes(delta: &DeviceSettings, current: &DeviceSettings) -> DeviceSettings {
    let differs = |wanted: Option<f64>, held: Option<f64>| wanted.filter(|_| wanted != held);
    DeviceSettings {
        center_hz: differs(delta.center_hz, current.center_hz),
        sample_rate: differs(delta.sample_rate, current.sample_rate),
        gains: delta
            .gains
            .iter()
            .filter(|gain| current.gain(&gain.stage) != Some(gain.value_db))
            .cloned()
            .collect(),
        extra: delta
            .extra
            .iter()
            .filter(|extra| !current.extra.contains(extra))
            .cloned()
            .collect(),
        ..DeviceSettings::default()
    }
}

/// Writes what `delta` carries, pausing a running stream as far as each setting needs.
pub fn push(link: &Link, delta: &DeviceSettings) -> Result<(), DeviceError> {
    let reference = delta
        .gains
        .iter()
        .find(|gain| gain.stage == GAIN)
        .map(|gain| reference_for_gain(gain.value_db));
    let preamp = delta
        .extra
        .iter()
        .find(|extra| extra.name == PREAMP)
        .and_then(|extra| extra.value.as_bool());
    let pause = if delta.sample_rate.is_some() || reference.is_some() || preamp.is_some() {
        Pause::Stream
    } else if delta.center_hz.is_some() {
        Pause::Acquisition
    } else {
        return Ok(());
    };
    link.paused(pause, |api| {
        if let Some(hz) = delta.center_hz {
            api.set_center(hz)?;
        }
        if let Some(dbm) = reference {
            api.set_reference(dbm)?;
        }
        if let Some(on) = preamp {
            api.set_preamp(on)?;
        }
        if let Some(rate) = delta.sample_rate {
            api.set_bandwidth(bandwidth_for(rate, &link.limits))?;
        }
        Ok(())
    })
}

/// What the analyser actually runs at, read back after the API had its say.
pub fn read_back(api: &dyn Rsa) -> Result<DeviceSettings, DeviceError> {
    Ok(DeviceSettings {
        center_hz: Some(api.center()?),
        sample_rate: Some(api.rate()?),
        gains: vec![GainValue {
            stage: GAIN.to_string(),
            value_db: -api.reference()?,
        }],
        ..DeviceSettings::default()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_moved_is_sent_again() {
        let current = DeviceSettings {
            center_hz: Some(100e6),
            sample_rate: Some(3.5e6),
            gains: vec![GainValue {
                stage: GAIN.to_string(),
                value_db: 30.0,
            }],
            ..DeviceSettings::default()
        };
        let same = changes(&current, &current);
        assert_eq!(same, DeviceSettings::default());
        let moved = changes(
            &DeviceSettings {
                center_hz: Some(101e6),
                ..current.clone()
            },
            &current,
        );
        assert_eq!(moved.center_hz, Some(101e6));
        assert_eq!(moved.sample_rate, None);
        assert!(moved.gains.is_empty());
    }
}
