use esp_idf_svc::eventloop::EspSystemEventLoop;
use esp_idf_svc::hal::modem::Modem;
use esp_idf_svc::http::server::{Configuration as HttpConfiguration, EspHttpServer};
use esp_idf_svc::io::{EspIOError, Write};
use esp_idf_svc::nvs::EspDefaultNvsPartition;
use esp_idf_svc::wifi::{
    AccessPointConfiguration, AuthMethod, BlockingWifi, ClientConfiguration, Configuration, EspWifi,
};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

#[derive(Debug, Clone)]
pub struct MqttConfig {
    pub broker_url: String,
    pub username: String,
    pub password: String,
    pub topic: String,
}

impl MqttConfig {
    pub fn is_valid(&self) -> bool {
        !self.broker_url.is_empty() && !self.topic.is_empty()
    }
}

#[derive(Debug, Clone)]
pub struct DeviceConfig {
    pub wifi_ssid: String,
    pub wifi_password: String,
    pub mqtt: MqttConfig,
}

pub struct ProvisionedDevice<'a> {
    pub wifi: BlockingWifi<EspWifi<'a>>,
    pub _server: EspHttpServer<'static>,
    pub config: DeviceConfig,
    pub wifi_connected: Arc<Mutex<bool>>,
}

pub struct WifiConfig {
    ssid: String,
    password: String,
}

impl WifiConfig {
    pub fn new(ssid: &str, password: &str) -> Self {
        Self {
            ssid: ssid.to_string(),
            password: password.to_string(),
        }
    }

    pub fn connect_or_provision<'a>(
        self,
        modem: Modem<'a>,
        nvs: EspDefaultNvsPartition,
    ) -> anyhow::Result<ProvisionedDevice<'a>> {
        let sysloop = EspSystemEventLoop::take()?;

        let wifi = EspWifi::new(modem, sysloop.clone(), Some(nvs.clone()))?;
        let mut wifi = BlockingWifi::wrap(wifi, sysloop.clone())?;

        let wifi_connected = Arc::new(Mutex::new(false));
        let shared_config: Arc<Mutex<Option<DeviceConfig>>> = Arc::new(Mutex::new(None));

        let server = Self::start_http_server(shared_config, nvs.clone())?;

        use crate::storage::load_config;

        if let Ok(Some(saved)) = load_config(nvs.clone()) {
            if Self::try_connect_with_retry(
                &mut wifi,
                &saved.wifi_ssid,
                &saved.wifi_password,
                3,
                Duration::from_secs(10),
                Duration::from_secs(2),
            )
            .is_ok()
            {
                *wifi_connected.lock().unwrap() = true;

                return Ok(ProvisionedDevice {
                    wifi,
                    _server: server,
                    config: saved,
                    wifi_connected,
                });
            }
        }

        if Self::try_connect_with_retry(
            &mut wifi,
            &self.ssid,
            &self.password,
            3,
            Duration::from_secs(10),
            Duration::from_secs(2),
        )
        .is_ok()
        {
            *wifi_connected.lock().unwrap() = true;
        } else {
            Self::start_ap(&mut wifi)?;
        }

        let config = DeviceConfig {
            wifi_ssid: self.ssid,
            wifi_password: self.password,
            mqtt: MqttConfig {
                broker_url: "".into(),
                username: "".into(),
                password: "".into(),
                topic: "".into(),
            },
        };

        Ok(ProvisionedDevice {
            wifi,
            _server: server,
            config,
            wifi_connected,
        })
    }

    fn try_connect_with_retry<'a>(
        wifi: &mut BlockingWifi<EspWifi<'a>>,
        ssid: &str,
        password: &str,
        attempts: u32,
        timeout: Duration,
        delay: Duration,
    ) -> anyhow::Result<()> {
        for _ in 0..attempts {
            if Self::try_connect_sta(wifi, ssid, password, timeout).is_ok() {
                return Ok(());
            }
            thread::sleep(delay);
        }
        Err(anyhow::anyhow!("Falha Wi-Fi"))
    }

    fn try_connect_sta<'a>(
        wifi: &mut BlockingWifi<EspWifi<'a>>,
        ssid: &str,
        password: &str,
        timeout: Duration,
    ) -> anyhow::Result<()> {
        Self::safe_stop(wifi);

        wifi.set_configuration(&Configuration::Client(ClientConfiguration {
            ssid: ssid.try_into().unwrap(),
            password: password.try_into().unwrap(),
            auth_method: AuthMethod::WPA2Personal,
            ..Default::default()
        }))?;

        wifi.start()?;
        wifi.connect()?;

        let start = Instant::now();

        while start.elapsed() < timeout {
            if wifi.is_connected()? {
                wifi.wait_netif_up()?;
                return Ok(());
            }
            thread::sleep(Duration::from_millis(500));
        }

        Err(anyhow::anyhow!("Timeout Wi-Fi"))
    }

    fn start_ap<'a>(wifi: &mut BlockingWifi<EspWifi<'a>>) -> anyhow::Result<()> {
        Self::safe_stop(wifi);

        wifi.set_configuration(&Configuration::AccessPoint(AccessPointConfiguration {
            ssid: "ESP32-Setup".try_into().unwrap(),
            password: "12345678".try_into().unwrap(),
            auth_method: AuthMethod::WPA2Personal,
            ..Default::default()
        }))?;

        wifi.start()?;
        Ok(())
    }

    fn safe_stop<'a>(wifi: &mut BlockingWifi<EspWifi<'a>>) {
        let _ = wifi.disconnect();
        let _ = wifi.stop();
    }

    fn start_http_server(
        shared: Arc<Mutex<Option<DeviceConfig>>>,
        nvs: EspDefaultNvsPartition,
    ) -> anyhow::Result<EspHttpServer<'static>> {
        let mut server = EspHttpServer::new(&HttpConfiguration::default())?;

        server.fn_handler("/", esp_idf_svc::http::Method::Get, move |req| {
            let mut resp = req.into_ok_response()?;
            resp.write_all(provisioning_html().as_bytes())?;
            Ok::<(), EspIOError>(())
        })?;

        let config_ref = shared.clone();
        let nvs_ref = nvs.clone();

        server.fn_handler("/save", esp_idf_svc::http::Method::Post, move |mut req| {
            use crate::storage::save_config;

            let mut body = [0u8; 2048];
            let len = req.read(&mut body)?;

            let raw = std::str::from_utf8(&body[..len]).unwrap_or_default();
            let parsed = Self::parse_form_urlencoded(raw);

            let wifi_ssid = parsed.get("wifi_ssid").cloned().unwrap_or_default();
            let wifi_password = parsed.get("wifi_password").cloned().unwrap_or_default();
            let mqtt_host = parsed.get("mqtt_host").cloned().unwrap_or_default();
            let mqtt_port = parsed
                .get("mqtt_port")
                .cloned()
                .unwrap_or_else(|| "1883".into());

            let mqtt_topic = parsed.get("mqtt_topic").cloned().unwrap_or_default();
            let mqtt_user = parsed.get("mqtt_user").cloned().unwrap_or_default();
            let mqtt_password = parsed.get("mqtt_password").cloned().unwrap_or_default();

            let broker_url = if mqtt_port == "8883" {
                format!("mqtts://{}:{}", mqtt_host, mqtt_port)
            } else {
                format!("mqtt://{}:{}", mqtt_host, mqtt_port)
            };

            let config = DeviceConfig {
                wifi_ssid,
                wifi_password,
                mqtt: MqttConfig {
                    broker_url,
                    username: mqtt_user,
                    password: mqtt_password,
                    topic: mqtt_topic,
                },
            };

            if let Err(e) = save_config(&config, nvs_ref.clone()) {
                log::error!("Erro ao salvar config: {:?}", e);
            }

            {
                let mut guard = config_ref.lock().unwrap();
                *guard = Some(config);
            }

            let mut resp = req.into_ok_response()?;
            resp.write_all(b"<h1>Salvo! Reiniciando...</h1>")?;

            std::thread::spawn(|| {
                std::thread::sleep(std::time::Duration::from_millis(500));
                unsafe {
                    esp_idf_svc::sys::esp_restart();
                }
            });

            Ok::<(), EspIOError>(())
        })?;

        Ok(server)
    }

    fn parse_form_urlencoded(data: &str) -> std::collections::HashMap<String, String> {
        let mut map = std::collections::HashMap::new();

        for pair in data.split('&') {
            let mut parts = pair.splitn(2, '=');
            let key = parts.next().unwrap_or_default();
            let value = parts.next().unwrap_or_default();

            map.insert(Self::url_decode(key), Self::url_decode(value));
        }

        map
    }

    fn url_decode(input: &str) -> String {
        let mut out = String::new();
        let bytes = input.as_bytes();
        let mut i = 0;

        while i < bytes.len() {
            match bytes[i] {
                b'+' => {
                    out.push(' ');
                    i += 1;
                }
                b'%' if i + 2 < bytes.len() => {
                    let hex = &input[i + 1..i + 3];
                    if let Ok(value) = u8::from_str_radix(hex, 16) {
                        out.push(value as char);
                        i += 3;
                    } else {
                        out.push('%');
                        i += 1;
                    }
                }
                b => {
                    out.push(b as char);
                    i += 1;
                }
            }
        }

        out
    }
}

fn provisioning_html() -> &'static str {
    include_str!("html/index.html")
}
