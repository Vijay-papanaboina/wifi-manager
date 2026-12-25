use std::collections::HashMap;
use zbus::zvariant::Value;

/// Build a NM connection settings dict for connecting to a WPA-PSK network.
pub(crate) fn build_wpa_psk_settings<'a>(
    ssid: &[u8],
    password: &'a str,
) -> HashMap<String, HashMap<String, Value<'a>>> {
    build_wpa_settings(ssid, password, "wpa-psk")
}

/// Build a NM connection settings dict for connecting to a SAE (WPA3) network.
pub(crate) fn build_wpa3_settings<'a>(
    ssid: &[u8],
    password: &'a str,
) -> HashMap<String, HashMap<String, Value<'a>>> {
    build_wpa_settings(ssid, password, "sae")
}

fn build_wpa_settings<'a>(
    ssid: &[u8],
    password: &'a str,
    key_mgmt: &'static str,
) -> HashMap<String, HashMap<String, Value<'a>>> {
    let mut settings = HashMap::new();
    let mut connection = HashMap::new();
    connection.insert("type".to_string(), Value::from("802-11-wireless"));
    settings.insert("connection".to_string(), connection);
    let mut wireless = HashMap::new();
    wireless.insert("ssid".to_string(), Value::from(ssid.to_vec()));
    settings.insert("802-11-wireless".to_string(), wireless);
    let mut security = HashMap::new();
    security.insert("key-mgmt".to_string(), Value::from(key_mgmt));
    security.insert("psk".to_string(), Value::from(password));
    settings.insert("802-11-wireless-security".to_string(), security);
    settings
}

/// Build an empty settings dict (for open networks — NM fills in the rest).
pub(crate) fn build_open_settings() -> HashMap<String, HashMap<String, Value<'static>>> {
    HashMap::new()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wpa_settings_preserve_raw_ssid() {
        let ssid = [0xff, 0, b'x'];
        for settings in
            [build_wpa_psk_settings(&ssid, "password"), build_wpa3_settings(&ssid, "password")]
        {
            let value = settings["802-11-wireless"]["ssid"].try_clone().unwrap();
            assert_eq!(Vec::<u8>::try_from(value).unwrap(), ssid);
        }
    }
}
