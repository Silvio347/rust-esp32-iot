# ESP32-S3 MQTT Sensor Simulator (Rust + ESP-IDF)

## Overview

This project is an embedded application written in Rust using ESP-IDF
for the ESP32-S3. It simulates sensor readings and publishes them to an
MQTT broker with strong fault tolerance.

## Purpose

The goal is to demonstrate a robust IoT architecture featuring: - Wi-Fi
connectivity with fallback strategies - Access Point provisioning with
web interface - Secure MQTT communication - Offline data persistence
using flash (NVS) - Automatic resend after reconnection - Reliable
timestamp handling (SNTP + fallback) - Unique device identification via
MAC address - Multithreading using FreeRTOS - Watchdog-ready design

## Features

### MQTT

-   Periodic publishing of simulated sensor data:
    -   temperature
    -   humidity
    -   battery
-   Payload contains:
    -   deviceId (MAC-based)
    -   timestamp
    -   counter (sequence number)

### Offline Queue (Critical)

-   If MQTT publish fails:
    -   data is stored in flash (NVS)
-   On reconnection:
    -   queued data is sent first
-   Queue limit:
    -   100 messages (FIFO)

### Wi-Fi Strategy

Connection attempts: 1. Stored credentials (flash) 2. Default
credentials (hardcoded) 3. Fallback to Access Point mode

### Provisioning via Web Interface

-   Access Point:
    -   SSID: ESP32-Setup
    -   Password: 12345678
-   Web page allows configuration of:
    -   Wi-Fi credentials
    -   MQTT (host, port, username, password, topic)
-   Configuration is saved in flash and device restarts

### Time Handling

-   SNTP synchronization when internet is available
-   Fallback to device uptime if time is invalid

### Device ID

-   Generated from MAC address

-   Example: A1B2C3D4E5F6

-   Final topic format: base_topic/deviceId

## Project Structure

src/ - main.rs -\> System initialization - wifi.rs -\> Wi-Fi + AP +
provisioning - mqtt.rs -\> MQTT client and logic - queue.rs -\>
Persistent offline queue - storage.rs -\> Flash storage (NVS)

## System Flow

1.  Device boots
2.  Initializes NVS and logging
3.  Attempts Wi-Fi connection
4.  Starts SNTP
5.  Initializes queue system
6.  Starts MQTT client
7.  Begins publish loop
8.  Handles reconnection and queue resend automatically

## Environment Setup

### Requirements

-   Rust (latest stable)
-   Cargo
-   LLVM (required by ESP toolchain)
-   ESP-IDF installed and configured
-   Python (for ESP-IDF tools)

### Important Notes

-   Project path must be short (Windows limitation)
-   Recommended path: C:/esp

### Install ESP-IDF

Follow official Espressif guide.

### Install Rust ESP toolchain

Install espup or use manual toolchain setup.

## Build and Flash

Build: cargo build

Flash: cargo run

Or using ESP-IDF: idf.py build idf.py flash monitor

## Configuration Notes

-   Default Wi-Fi credentials are hardcoded in main.rs
-   MQTT fallback credentials are also defined there
-   For production, always use provisioning via AP

## Watchdog

The project is designed to be compatible with watchdog usage. Long
blocking operations are avoided and loops are controlled with delays.

## Environment

Tested with:

- Rust: 1.75+
- Cargo: 1.75+
- Target: xtensa-esp32s3-espidf
- ESP-IDF: v5.5.3 (tools) / v5.4.1 (bindings)
- esp-idf-svc: git (master)
- esp-idf-hal: git (master)
- esp-idf-sys: git (master)
- embuild: 0.33

OS:
- Windows 10/11 (recommended path: C:/)

See Cargo.toml for full dependency list.

## Limitations

-   Queue size limited to 100 messages
-   Flash wear not optimized for heavy write scenarios
-   No TLS certificate customization beyond default bundle

## Possible Improvements

-   Add OTA updates
-   Improve queue persistence strategy
-   Add real sensor integration
-   Add configuration validation
-   Add metrics and health monitoring

## License

This project is for educational and prototyping purposes.
