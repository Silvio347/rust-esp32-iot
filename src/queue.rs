use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

use esp_idf_svc::nvs::{EspDefaultNvsPartition, EspNvs};

const NAMESPACE: &str = "queue";
const KEY: &str = "payloads";

const MAX_QUEUE: usize = 100;

#[derive(Clone)]
pub struct QueueManager {
    queue: Arc<Mutex<VecDeque<String>>>,
    nvs: EspDefaultNvsPartition,
    last_save: Arc<Mutex<std::time::Instant>>,
}

impl QueueManager {
    pub fn new(nvs: EspDefaultNvsPartition) -> Self {
        let manager = Self {
            queue: Arc::new(Mutex::new(VecDeque::new())),
            nvs,
            last_save: Arc::new(Mutex::new(std::time::Instant::now())),
        };

        manager.load_from_flash();
        manager
    }

    pub fn push(&self, payload: String) {
        let mut q = self.queue.lock().unwrap();

        if q.len() >= MAX_QUEUE {
            log::warn!("Fila cheia, descartando mais antigo");
            q.pop_front();
        }

        q.push_back(payload);
        drop(q);

        self.force_save(); // CRÍTICO
    }

    fn force_save(&self) {
        if let Ok(nvs) = EspNvs::new(self.nvs.clone(), NAMESPACE, true) {
            let q = self.queue.lock().unwrap();

            match serde_json::to_string(&*q) {
                Ok(data) => {
                    if let Err(e) = nvs.set_str(KEY, &data) {
                        log::error!("Erro salvando fila: {:?}", e);
                    }
                }
                Err(e) => {
                    log::error!("Erro serializando fila: {:?}", e);
                }
            }
        }
    }

    pub fn pop(&self) -> Option<String> {
        let mut q = self.queue.lock().unwrap();
        let item = q.pop_front();
        drop(q);

        self.save_to_flash();
        item
    }

    pub fn peek(&self) -> Option<String> {
        let q = self.queue.lock().unwrap();
        q.front().cloned()
    }

    fn save_to_flash(&self) {
        let should_save = {
            let mut last = self.last_save.lock().unwrap();

            if last.elapsed().as_secs() < 10 {
                false
            } else {
                *last = std::time::Instant::now();
                true
            }
        };

        if !should_save {
            return;
        }

        if let Ok(nvs) = EspNvs::new(self.nvs.clone(), NAMESPACE, true) {
            let q = self.queue.lock().unwrap();

            if let Ok(data) = serde_json::to_string(&*q) {
                let _ = nvs.set_str(KEY, &data);
            }
        }
    }

    fn load_from_flash(&self) {
        if let Ok(nvs) = EspNvs::new(self.nvs.clone(), NAMESPACE, false) {
            let mut buf = [0u8; 2048];

            if let Ok(Some(data)) = nvs.get_str(KEY, &mut buf) {
                let mut q = self.queue.lock().unwrap();

                if let Ok(vec) = serde_json::from_str::<Vec<String>>(data) {
                    for item in vec {
                        q.push_back(item);
                    }
                } else {
                    log::error!("Erro desserializando fila");
                }
            }
        }
    }
}
