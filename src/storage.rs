use esp_idf_svc::nvs::{EspDefaultNvsPartition, EspNvs};

use crate::wifi::{DeviceConfig, MqttConfig};

const NAMESPACE: &str = "config";

pub fn save_config(
    config: &DeviceConfig,
    partition: EspDefaultNvsPartition,
) -> anyhow::Result<()> {
    let nvs = EspNvs::new(partition, NAMESPACE, true)?;

    nvs.set_str("wifi_ssid", &config.wifi_ssid)?;
    nvs.set_str("wifi_pass", &config.wifi_password)?;

    nvs.set_str("mqtt_url", &config.mqtt.broker_url)?;
    nvs.set_str("mqtt_user", &config.mqtt.username)?;
    nvs.set_str("mqtt_pass", &config.mqtt.password)?;
    nvs.set_str("mqtt_topic", &config.mqtt.topic)?;

    log::info!("Config salva na NVS");
    Ok(())
}

pub fn load_config(
    partition: EspDefaultNvsPartition,
) -> anyhow::Result<Option<DeviceConfig>> {
    let nvs = EspNvs::new(partition, NAMESPACE, false)?;

    let mut wifi_ssid_buf = [0u8; 128];
    let mut wifi_pass_buf = [0u8; 128];
    let mut mqtt_url_buf = [0u8; 192];
    let mut mqtt_user_buf = [0u8; 128];
    let mut mqtt_pass_buf = [0u8; 128];
    let mut mqtt_topic_buf = [0u8; 128];

    let wifi_ssid = nvs.get_str("wifi_ssid", &mut wifi_ssid_buf)?;
    if wifi_ssid.is_none() {
        return Ok(None);
    }

    let config = DeviceConfig {
        wifi_ssid: wifi_ssid.unwrap_or("").to_string(),
        wifi_password: nvs
            .get_str("wifi_pass", &mut wifi_pass_buf)?
            .unwrap_or("")
            .to_string(),
        mqtt: MqttConfig {
            broker_url: nvs
                .get_str("mqtt_url", &mut mqtt_url_buf)?
                .unwrap_or("")
                .to_string(),
            username: nvs
                .get_str("mqtt_user", &mut mqtt_user_buf)?
                .unwrap_or("")
                .to_string(),
            password: nvs
                .get_str("mqtt_pass", &mut mqtt_pass_buf)?
                .unwrap_or("")
                .to_string(),
            topic: nvs
                .get_str("mqtt_topic", &mut mqtt_topic_buf)?
                .unwrap_or("")
                .to_string(),
        },
    };

    Ok(Some(config))
}