//! Wi-Fi Direct peer matching and ordering (`NearbyDevices.kt`).

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NearbyDevice {
    pub name: String,
    pub address: String,
    pub is_car: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RememberedCar {
    pub name: String,
    pub address: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "device")]
pub enum CarMatch {
    Found(NearbyDevice),
    SameName(NearbyDevice),
    None,
}

pub fn find_car(peers: &[NearbyDevice], car: &RememberedCar) -> CarMatch {
    if let Some(d) = peers
        .iter()
        .find(|d| d.address.eq_ignore_ascii_case(&car.address))
    {
        return CarMatch::Found(d.clone());
    }
    if let Some(d) = peers.iter().find(|d| d.name == car.name) {
        return CarMatch::SameName(d.clone());
    }
    CarMatch::None
}

pub fn is_car_type(primary_device_type: Option<&str>) -> bool {
    let Some(t) = primary_device_type else {
        return false;
    };
    let prefix = t.split('-').next().unwrap_or("");
    matches!(prefix, "7" | "8")
}

pub fn list_order(peers: &[NearbyDevice], remembered: Option<&RememberedCar>) -> Vec<NearbyDevice> {
    let mut out = peers.to_vec();
    out.sort_by(|a, b| {
        let a_rem = remembered.is_some_and(|r| a.address.eq_ignore_ascii_case(&r.address));
        let b_rem = remembered.is_some_and(|r| b.address.eq_ignore_ascii_case(&r.address));
        b_rem
            .cmp(&a_rem)
            .then_with(|| b.is_car.cmp(&a.is_car))
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_by_address_only() {
        let car = RememberedCar {
            name: "Geely".into(),
            address: "AA:BB:CC:DD:EE:FF".into(),
        };
        assert_eq!(
            CarMatch::Found(NearbyDevice {
                name: "Other name".into(),
                address: "aa:bb:cc:dd:ee:ff".into(),
                is_car: true,
            }),
            find_car(
                &[NearbyDevice {
                    name: "Other name".into(),
                    address: "aa:bb:cc:dd:ee:ff".into(),
                    is_car: true,
                }],
                &car
            )
        );
        assert_eq!(
            CarMatch::SameName(NearbyDevice {
                name: "Geely".into(),
                address: "11:22:33:44:55:66".into(),
                is_car: true,
            }),
            find_car(
                &[NearbyDevice {
                    name: "Geely".into(),
                    address: "11:22:33:44:55:66".into(),
                    is_car: true,
                }],
                &car
            )
        );
        assert_eq!(CarMatch::None, find_car(&[], &car));
    }

    #[test]
    fn car_types_are_display_or_multimedia() {
        assert!(is_car_type(Some("8-0050F204-2")));
        assert!(is_car_type(Some("7-0050F204-1")));
        assert!(!is_car_type(Some("10-0050F204-5")));
        assert!(!is_car_type(None));
    }
}
