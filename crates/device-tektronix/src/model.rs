use sdrmm_wire::{DeviceBackend, DeviceInfo};

pub const DRIVER_ID: DeviceBackend = DeviceBackend::Tektronix;

/// One analyser the API's search lists. The id only lives until the next search.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Found {
    pub id: i32,
    pub serial: String,
    pub model: String,
}

impl Found {
    #[must_use]
    pub fn describe(&self) -> DeviceInfo {
        DeviceInfo {
            driver: DRIVER_ID,
            key: self.serial.clone(),
            label: format!("Tektronix {} {}", self.model, self.serial),
            serial: Some(self.serial.clone()),
            profile: None,
        }
    }
}

/// What the connected analyser tunes and how wide its IQ stream goes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Limits {
    pub center_min: f64,
    pub center_max: f64,
    pub bandwidth_min: f64,
    pub bandwidth_max: f64,
}

/// One block of the IQ stream, already copied into the caller's buffer.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Chunk {
    pub pairs: usize,
    pub timestamp: u64,
    pub status: u32,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_found_analyser_is_listed_by_serial_with_its_model_in_the_label() {
        let found = Found {
            id: 0,
            serial: "B010123".to_string(),
            model: "RSA306".to_string(),
        };
        let info = found.describe();
        assert_eq!(info.key, "B010123");
        assert_eq!(info.label, "Tektronix RSA306 B010123");
        assert_eq!(info.serial.as_deref(), Some("B010123"));
    }
}
