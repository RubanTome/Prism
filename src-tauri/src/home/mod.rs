//! Makes the lights appear in Home Assistant, through an MQTT broker.
//!
//! One task keeps the connection and receives commands, another one publishes.
//! The broker keeps the messages, so Home Assistant may restart at any time.

mod config;
mod messages;

use crate::{lock, tray, Prism};
use config::Config;
use messages::{Identity, Messages};
use rumqttc::{
    AsyncClient, ConnectReturnCode, ConnectionError, Event, EventLoop, LastWill, MqttOptions,
    Outgoing, Packet, QoS,
};
use serde::{Deserialize, Serialize};
use std::{path::PathBuf, sync::Mutex, time::Duration};
use tauri::{
    async_runtime::{self, JoinHandle},
    AppHandle, Emitter, Manager, State,
};
use tokio::{
    sync::mpsc::{unbounded_channel, UnboundedReceiver, UnboundedSender},
    time::{sleep, timeout},
};

const EVENT: &str = "home-changed";
const KEEP_ALIVE: Duration = Duration::from_secs(30);
const RETRY: Duration = Duration::from_secs(10);
/// Dragging a slider publishes this often at most.
const BURST: Duration = Duration::from_millis(150);
const GOODBYE: Duration = Duration::from_secs(2);
/// The default of the client is too small for a long list of modes.
const MAX_PACKET: usize = 256 * 1024;

#[derive(Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
enum Status {
    Off,
    Connecting,
    Connected,
    /// Nothing answers at this address.
    Unreachable,
    /// The broker does not accept the user name or the password.
    Refused,
}

enum Signal {
    Connected,
    Lost,
    /// The lighting or the devices changed.
    Changed,
    /// The broker holds this message from an earlier run.
    Found(String),
    Stop,
}

struct Bridge {
    connection: JoinHandle<()>,
    /// Returns whether it said goodbye to the broker.
    publisher: JoinHandle<bool>,
}

pub struct Home {
    path: PathBuf,
    config: Mutex<Config>,
    status: Mutex<Status>,
    signals: Mutex<Option<UnboundedSender<Signal>>>,
    /// Held while the connection is being replaced.
    bridge: tokio::sync::Mutex<Option<Bridge>>,
}

impl Home {
    pub fn open(dir: PathBuf) -> Self {
        let path = dir.join("home-assistant.json");
        Self {
            config: Mutex::new(Config::load(&path)),
            path,
            status: Mutex::new(Status::Off),
            signals: Mutex::new(None),
            bridge: tokio::sync::Mutex::new(None),
        }
    }

    /// Call when the lighting or the devices changed.
    pub fn changed(&self) {
        self.signal(Signal::Changed);
    }

    fn signal(&self, signal: Signal) {
        if let Some(signals) = lock(&self.signals).as_ref() {
            let _ = signals.send(signal);
        }
    }
}

/// What the window shows. The password never goes back to it.
#[derive(Clone, Serialize)]
pub struct View {
    enabled: bool,
    host: String,
    port: u16,
    username: String,
    has_password: bool,
    status: Status,
}

#[derive(Deserialize)]
pub struct Form {
    enabled: bool,
    host: String,
    port: u16,
    username: String,
    /// None keeps the saved one.
    password: Option<String>,
}

fn view(home: &Home) -> View {
    let config = lock(&home.config).clone();
    View {
        enabled: config.enabled,
        has_password: config.has_password(),
        host: config.host,
        port: config.port,
        username: config.username,
        status: *lock(&home.status),
    }
}

#[tauri::command]
pub fn get_home(prism: State<Prism>) -> View {
    view(&prism.home)
}

#[tauri::command]
pub async fn set_home(app: AppHandle, form: Form) -> Result<(), String> {
    let home = &app.state::<Prism>().home;
    let mut config = lock(&home.config).clone();
    config.host = config::clean_host(&form.host);
    config.port = form.port;
    config.username = form.username.trim().into();
    config.enabled = form.enabled && !config.host.is_empty();
    if let Some(password) = form.password {
        config.set_password(&password)?;
    }
    config.save(&home.path).map_err(|e| e.to_string())?;
    *lock(&home.config) = config;
    connect(&app).await;
    Ok(())
}

/// Replaces the connection with one that follows the current settings.
pub async fn connect(app: &AppHandle) {
    let home = &app.state::<Prism>().home;
    let mut bridge = home.bridge.lock().await;
    if let Some(old) = bridge.take() {
        home.signal(Signal::Stop);
        stop(old).await;
    }
    *lock(&home.signals) = None;
    let config = lock(&home.config).clone();
    if config.enabled {
        set_status(app, Status::Connecting);
        *bridge = Some(start(app, &config));
    } else {
        set_status(app, Status::Off);
    }
}

async fn stop(mut bridge: Bridge) {
    if let Ok(Ok(true)) = timeout(GOODBYE, &mut bridge.publisher).await {
        let _ = timeout(GOODBYE, &mut bridge.connection).await;
    }
    bridge.publisher.abort();
    bridge.connection.abort();
}

fn start(app: &AppHandle, config: &Config) -> Bridge {
    let identity = Identity {
        node: config.node.clone(),
        computer: std::env::var("COMPUTERNAME").unwrap_or_else(|_| "Windows".into()),
        version: app.package_info().version.to_string(),
        french: tray::is_french(),
    };
    let mut options = MqttOptions::new(format!("prism-{}", config.node), &config.host, config.port);
    options
        .set_keep_alive(KEEP_ALIVE)
        .set_max_packet_size(MAX_PACKET, MAX_PACKET)
        .set_last_will(LastWill::new(
            identity.status_topic(),
            "offline",
            QoS::AtLeastOnce,
            true,
        ));
    if !config.username.is_empty() {
        options.set_credentials(&config.username, config.password());
    }
    let (client, events) = AsyncClient::new(options, 64);
    let (signals, receiver) = unbounded_channel();
    *lock(&app.state::<Prism>().home.signals) = Some(signals.clone());
    Bridge {
        connection: async_runtime::spawn(receive(app.clone(), identity.clone(), events, signals)),
        publisher: async_runtime::spawn(publish(app.clone(), identity, client, receiver)),
    }
}

fn set_status(app: &AppHandle, status: Status) {
    let home = &app.state::<Prism>().home;
    if std::mem::replace(&mut *lock(&home.status), status) != status {
        let _ = app.emit(EVENT, view(home));
    }
}

/// Keeps the connection open and carries out what Home Assistant asks.
async fn receive(
    app: AppHandle,
    identity: Identity,
    mut events: EventLoop,
    signals: UnboundedSender<Signal>,
) {
    let mut leaving = false;
    loop {
        match events.poll().await {
            Ok(Event::Incoming(Packet::ConnAck(_))) => {
                set_status(&app, Status::Connected);
                let _ = signals.send(Signal::Connected);
            }
            Ok(Event::Incoming(Packet::Publish(message))) => {
                if let Some(target) = identity.target(&message.topic) {
                    // A kept command is an old one: the lights already moved on.
                    if !message.retain {
                        crate::change_lighting(&app, |state, devices| {
                            identity.apply(state, devices, target, &message.payload)
                        });
                    }
                } else if message.retain {
                    let _ = signals.send(Signal::Found(message.topic));
                }
            }
            // Closing first could lose the last messages, so the broker does it.
            Ok(Event::Outgoing(Outgoing::Disconnect)) => leaving = true,
            Ok(_) => {}
            Err(_) if leaving => return,
            Err(e) => {
                let _ = signals.send(Signal::Lost);
                set_status(&app, problem(&e));
                sleep(RETRY).await;
            }
        }
    }
}

fn problem(error: &ConnectionError) -> Status {
    match error {
        ConnectionError::ConnectionRefused(
            ConnectReturnCode::BadUserNamePassword | ConnectReturnCode::NotAuthorized,
        ) => Status::Refused,
        _ => Status::Unreachable,
    }
}

/// Keeps the messages held by the broker up to date.
async fn publish(
    app: AppHandle,
    identity: Identity,
    client: AsyncClient,
    mut signals: UnboundedReceiver<Signal>,
) -> bool {
    let mut held = Messages::new();
    let mut connected = false;
    while let Some(first) = signals.recv().await {
        if matches!(first, Signal::Changed) {
            sleep(BURST).await;
        }
        let mut stopping = false;
        let mut next = Some(first);
        while let Some(signal) = next {
            match signal {
                Signal::Connected => {
                    connected = true;
                    // The broker may have restarted without its messages.
                    held.clear();
                    for topic in [identity.command_topics(), identity.discovery_topics()] {
                        let _ = client.subscribe(topic, QoS::AtLeastOnce).await;
                    }
                }
                Signal::Lost => connected = false,
                Signal::Changed => {}
                // Unknown content: it is replaced, or removed if the device is gone.
                Signal::Found(topic) => {
                    held.entry(topic).or_default();
                }
                Signal::Stop => stopping = true,
            }
            next = signals.try_recv().ok();
        }
        if !connected {
            if stopping {
                return false;
            }
            continue;
        }
        let wanted = if stopping {
            // Takes the lights out of Home Assistant.
            Messages::new()
        } else {
            let prism = app.state::<Prism>();
            let state = prism.lighting();
            match prism.devices() {
                Some(devices) => identity.messages(&state, &devices),
                // They are being searched for, which ends with a signal.
                None => continue,
            }
        };
        for (topic, message) in difference(&held, &wanted) {
            let _ = client.publish(topic, QoS::AtLeastOnce, true, message).await;
        }
        held = wanted;
        if stopping {
            return client.disconnect().await.is_ok();
        }
    }
    false
}

/// What to publish to go from `held` to `wanted`. An empty message removes one.
fn difference(held: &Messages, wanted: &Messages) -> Vec<(String, String)> {
    let removed = held
        .keys()
        .filter(|topic| !wanted.contains_key(*topic))
        .map(|topic| (topic.clone(), String::new()));
    let changed = wanted
        .iter()
        .filter(|(topic, message)| held.get(*topic) != Some(message))
        .map(|(topic, message)| (topic.clone(), message.clone()));
    removed.chain(changed).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn publishes_only_what_changed() {
        let messages = |list: &[(&str, &str)]| -> Messages {
            list.iter()
                .map(|(topic, message)| (topic.to_string(), message.to_string()))
                .collect()
        };
        let held = messages(&[("gone", "x"), ("same", "1"), ("moved", "1")]);
        let wanted = messages(&[("same", "1"), ("moved", "2"), ("new", "1")]);
        let expected = [("gone", ""), ("moved", "2"), ("new", "1")];
        assert_eq!(
            difference(&held, &wanted),
            expected.map(|(topic, message)| (topic.to_string(), message.to_string()))
        );
    }
}
