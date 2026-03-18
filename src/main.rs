mod mqtt;
mod queue;
mod storage;
mod wifi;

use crate::queue::QueueManager;
use esp_idf_svc::hal::peripherals::Peripherals;
use esp_idf_svc::log::EspLogger;
use esp_idf_svc::nvs::EspDefaultNvsPartition;
use esp_idf_svc::sys;
use mqtt::MqttSimulator;
use wifi::{MqttConfig, WifiConfig};

use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

fn main() -> anyhow::Result<()> {
    init_system();

    let (wifi_connected, mqtt_cfg, nvs) = setup_wifi()?;

    // keep alive
    let _sntp = start_sntp()?;

    let queue = QueueManager::new(nvs.clone());

    let mqtt = setup_mqtt(mqtt_cfg, wifi_connected.clone(), queue);

    mqtt.start();

    loop {
        thread::sleep(Duration::from_secs(60));
    }
}

fn init_system() {
    sys::link_patches();
    EspLogger::initialize_default();

    thread::sleep(Duration::from_secs(2));
}

fn setup_wifi() -> anyhow::Result<(Arc<Mutex<bool>>, MqttConfig, EspDefaultNvsPartition)> {
    let peripherals = Peripherals::take().unwrap();
    let nvs = EspDefaultNvsPartition::take()?;

    let wifi_cfg = WifiConfig::new("ssid", "pwd");

    let provisioned = wifi_cfg.connect_or_provision(peripherals.modem, nvs.clone())?;

    let mut wifi = provisioned.wifi;
    let wifi_connected = provisioned.wifi_connected.clone();

    // wifi monitor
    thread::spawn({
        let wifi_connected = wifi_connected.clone();

        move || loop {
            match wifi.is_connected() {
                Ok(true) => {
                    *wifi_connected.lock().unwrap() = true;
                }
                _ => {
                    log::warn!("Wi-Fi caiu, reconectando...");
                    let _ = wifi.connect();
                    *wifi_connected.lock().unwrap() = false;
                }
            }

            thread::sleep(Duration::from_secs(5));
        }
    });

    Ok((wifi_connected, provisioned.config.mqtt, nvs))
}

fn start_sntp() -> anyhow::Result<esp_idf_svc::sntp::EspSntp<'static>> {
    use esp_idf_svc::sntp::{EspSntp, SntpConf};

    let sntp = EspSntp::new(&SntpConf::default())?;

    log::info!("SNTP iniciado");

    Ok(sntp)
}

fn setup_mqtt(
    mqtt_cfg: MqttConfig,
    wifi_connected: Arc<Mutex<bool>>,
    queue: QueueManager,
) -> MqttSimulator {
    let (broker, topic, user, pass) = if mqtt_cfg.is_valid() {
        log::info!("MQTT da flash");
        (
            mqtt_cfg.broker_url,
            mqtt_cfg.topic,
            mqtt_cfg.username,
            mqtt_cfg.password,
        )
    } else {
        log::warn!("MQTT fallback");
        (
            "mqtts://4...s1.eu.hivemq.cloud:8883".to_string(),
            "test/esp32s3".to_string(),
            "teste123".to_string(),
            "Teste123".to_string(),
        )
    };

    MqttSimulator::new(&broker, &topic, &user, &pass, wifi_connected, queue)
}
