use crate::queue::QueueManager;
use esp_idf_svc::hal::sys as esp_sys;
use esp_idf_svc::mqtt::client::{EspMqttClient, EventPayload, MqttClientConfiguration, QoS};
use esp_idf_svc::sys;
use serde_json::json;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;
use std::time::{SystemTime, UNIX_EPOCH};

pub struct MqttSimulator {
    broker_url: String,
    topic: String,
    username: String,
    password: String,
    wifi_connected: Arc<Mutex<bool>>,
    mqtt_connected: Arc<Mutex<bool>>,
    queue: QueueManager,
}

pub struct SensorData {
    temperature: f32,
    humidity: f32,
    battery: f32,
}

impl MqttSimulator {
    fn simulate_sensor(counter: u32) -> SensorData {
        SensorData {
            temperature: 20.0 + ((counter % 15) as f32 * 0.5),
            humidity: 50.0 + ((counter % 20) as f32 * 0.7),
            battery: 12.5 - ((counter % 10) as f32 * 0.05),
        }
    }

    pub fn get_device_id() -> String {
        let mut mac = [0u8; 6];

        unsafe {
            esp_sys::esp_read_mac(mac.as_mut_ptr(), esp_sys::esp_mac_type_t_ESP_MAC_WIFI_STA);
        }

        format!(
            "{:02X}{:02X}{:02X}{:02X}{:02X}{:02X}",
            mac[0], mac[1], mac[2], mac[3], mac[4], mac[5]
        )
    }

    fn get_uptime() -> u64 {
        unsafe { esp_idf_svc::sys::esp_timer_get_time() as u64 / 1_000_000 }
    }

    pub fn get_timestamp() -> u64 {
        match SystemTime::now().duration_since(UNIX_EPOCH) {
            Ok(dur) => {
                let ts = dur.as_secs();

                // Proteção contra timestamp inválido
                if ts > 1_600_000_000 {
                    // depois de 2020 → válido
                    ts
                } else {
                    Self::get_uptime()
                }
            }
            Err(_) => Self::get_uptime(),
        }
    }

    pub fn new(
        broker_url: &str,
        topic: &str,
        username: &str,
        password: &str,
        wifi_connected: Arc<Mutex<bool>>,
        queue: QueueManager,
    ) -> Self {
        Self {
            broker_url: broker_url.to_string(),
            topic: topic.to_string(),
            username: username.to_string(),
            password: password.to_string(),
            wifi_connected,
            mqtt_connected: Arc::new(Mutex::new(false)),
            queue,
        }
    }

    pub fn start(&self) {
        let broker = self.broker_url.clone();
        let base_topic = self.topic.clone();
        let username = self.username.clone();
        let password = self.password.clone();
        let wifi_connected = self.wifi_connected.clone();
        let mqtt_connected = self.mqtt_connected.clone();
        let queue = self.queue.clone();

        thread::spawn(move || {
            let topic = format!("{}/{}", base_topic, Self::get_device_id());
            let mut counter: u32 = 0;

            loop {
                // espera Wi-Fi
                if !*wifi_connected.lock().unwrap() {
                    log::warn!("Wi-Fi offline...");
                    thread::sleep(Duration::from_secs(3));
                    continue;
                }

                log::info!("Conectando MQTT...");

                let conf = MqttClientConfiguration {
                    client_id: Some("esp32s3_rust_simulator"),
                    username: Some(username.as_str()),
                    password: Some(password.as_str()),
                    crt_bundle_attach: Some(sys::esp_crt_bundle_attach),
                    ..Default::default()
                };

                let (mut client, mut connection) = match EspMqttClient::new(&broker, &conf) {
                    Ok(c) => c,
                    Err(e) => {
                        log::error!("Erro criando MQTT: {:?}", e);
                        thread::sleep(Duration::from_secs(5));
                        continue;
                    }
                };

                let conn_flag = mqtt_connected.clone();

                // THREAD 1 → EVENTOS MQTT
                thread::spawn(move || loop {
                    match connection.next() {
                        Ok(event) => match event.payload() {
                            EventPayload::Connected(_) => {
                                log::info!("MQTT conectado");
                                *conn_flag.lock().unwrap() = true;
                            }
                            EventPayload::Disconnected => {
                                log::warn!("MQTT desconectado");
                                *conn_flag.lock().unwrap() = false;
                                break;
                            }
                            _ => {}
                        },
                        Err(e) => {
                            log::warn!("Erro MQTT: {:?}", e);
                            *conn_flag.lock().unwrap() = false;
                            break;
                        }
                    }
                });

                // THREAD 2 → PUBLISH LOOP
                loop {
                    if !*wifi_connected.lock().unwrap() {
                        log::warn!("Wi-Fi caiu");
                        break;
                    }

                    if !*mqtt_connected.lock().unwrap() {
                        thread::sleep(Duration::from_secs(1));
                        continue;
                    }

                    // Tenta reenviar fila primeiro
                    if let Some(pending) = queue.peek() {
                        if let Err(e) =
                            client.publish(&topic, QoS::AtLeastOnce, false, pending.as_bytes())
                        {
                            log::warn!("Erro reenviando fila: {:?}", e);
                            break;
                        } else {
                            log::info!("Reenviado da fila");
                            queue.pop();
                            continue;
                        }
                    }

                    let sensor = Self::simulate_sensor(counter);

                    let payload = json!({
                        "deviceId": Self::get_device_id(),
                        "timestamp": Self::get_timestamp(),
                        "counter": counter,
                        "battery": format!("{:.2}", sensor.battery),
                    "temperature": format!("{:.2}", sensor.temperature),
                    "humidity": format!("{:.2}", sensor.humidity),
                    })
                    .to_string();

                    if let Err(e) =
                        client.publish(&topic, QoS::AtLeastOnce, false, payload.as_bytes())
                    {
                        log::warn!("Erro publish: {:?} → salvando na fila", e);

                        queue.push(payload);

                        *mqtt_connected.lock().unwrap() = false;

                        break;
                    }

                    log::info!("Publicado {}", topic);

                    counter += 1;
                    thread::sleep(Duration::from_secs(2));
                }

                *mqtt_connected.lock().unwrap() = false;
                log::warn!("Reconectando MQTT em 5s...");
                thread::sleep(Duration::from_secs(5));
            }
        });
    }
}
