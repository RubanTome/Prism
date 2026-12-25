//! What Prism and Home Assistant say to each other, without the connection.
//!
//! Lights use the JSON schema of the MQTT integration:
//! https://www.home-assistant.io/integrations/light.mqtt/#json-schema
//! The attributes are for the dashboard card in src/card.

use prism_core::{DeviceInfo, Effect, Lighting, LightingState, Rgb, Source};
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::BTreeMap;

/// Topic to retained message.
pub type Messages = BTreeMap<String, String>;

const ALL: &str = "all";
const SPEED: &str = "speed";
const SYNC: &str = "sync";
const EFFECTS: [(Effect, &str, &str); 12] = [
    // The names of src/lib/i18n.ts, in French then in English.
    (Effect::Static, "Fixe", "Solid"),
    (Effect::Breathing, "Respiration", "Breathing"),
    (Effect::Wave, "Vague", "Wave"),
    (Effect::Spectrum, "Spectre", "Spectrum"),
    (Effect::Comet, "Comète", "Comet"),
    (Effect::Stars, "Étoiles", "Starry night"),
    (Effect::Strobe, "Flash", "Strobe"),
    (Effect::Cycle, "Cycle", "Cycle"),
    (Effect::Fire, "Feu", "Fire"),
    (Effect::MusicPulse, "Pulsation", "Beat"),
    (Effect::MusicSpectrum, "Égaliseur", "Equalizer"),
    (Effect::MusicMeter, "Volume", "Volume"),
];

/// How this copy of Prism appears in Home Assistant.
#[derive(Clone)]
pub struct Identity {
    pub node: String,
    pub computer: String,
    pub version: String,
    pub french: bool,
}

#[derive(Deserialize)]
struct Command {
    state: Option<String>,
    brightness: Option<f32>,
    color: Option<Color>,
    effect: Option<String>,
}

#[derive(Deserialize)]
struct Color {
    r: f32,
    g: f32,
    b: f32,
}

impl Identity {
    /// Says whether Prism is running. The broker changes it if Prism vanishes.
    pub fn status_topic(&self) -> String {
        format!("prism/{}/status", self.node)
    }

    pub fn command_topics(&self) -> String {
        self.topic("+", "set")
    }

    pub fn discovery_topics(&self) -> String {
        self.discovery("+", "+")
    }

    /// The entity a command is for.
    pub fn target<'a>(&self, topic: &'a str) -> Option<&'a str> {
        topic
            .strip_prefix(&format!("prism/{}/", self.node))?
            .strip_suffix("/set")
    }

    fn topic(&self, entity: &str, what: &str) -> String {
        format!("prism/{}/{entity}/{what}", self.node)
    }

    fn discovery(&self, component: &str, entity: &str) -> String {
        format!(
            "homeassistant/{component}/prism_{}/{entity}/config",
            self.node
        )
    }

    fn say(&self, fr: &'static str, en: &'static str) -> &'static str {
        if self.french {
            fr
        } else {
            en
        }
    }

    /// Every message the broker should hold for this PC.
    pub fn messages(&self, state: &LightingState, devices: &[DeviceInfo]) -> Messages {
        let mut messages = Messages::new();
        messages.insert(self.status_topic(), "online".into());

        let effects = self.effect_list(state);
        let everything = self.say("Tout l’éclairage", "All lights");
        let shared = (ALL.to_string(), everything.to_string(), state.power);
        let lights = devices.iter().map(|device| {
            let name = self.device_name(device);
            (slug(&device.id), name, state.is_on(&device.id))
        });
        let shown = std::iter::once(&state.shared).chain(
            devices
                .iter()
                .map(|device| state.overrides.get(&device.id).unwrap_or(&state.shared)),
        );
        for ((entity, name, on), lighting) in std::iter::once(shared).chain(lights).zip(shown) {
            let config = json!({
                "name": name,
                "schema": "json",
                "state_topic": self.topic(&entity, "state"),
                "json_attributes_topic": self.topic(&entity, "attributes"),
                "supported_color_modes": ["rgb"],
                "brightness": true,
                "effect": true,
                "effect_list": effects,
                "flash": false,
                "transition": false,
                "icon": if entity == ALL { "mdi:desktop-tower-monitor" } else { "mdi:led-strip-variant" },
            });
            self.announce(&mut messages, "light", &entity, config);
            let light = self.light_state(on, lighting, state);
            messages.insert(self.topic(&entity, "state"), light.to_string());
            let device = devices.iter().find(|device| slug(&device.id) == entity);
            let details = json!({ "prism": {
                "kind": device.map(|device| device.kind),
                "leds": device.map(|device| state.led_count(device)),
                "synced": device.map(|device| !state.overrides.contains_key(&device.id)),
                "lighting": lighting,
            }});
            messages.insert(self.topic(&entity, "attributes"), details.to_string());
        }

        let config = json!({
            "name": self.say("Vitesse des effets", "Effect speed"),
            "state_topic": self.topic(SPEED, "state"),
            "min": 0,
            "max": 100,
            "unit_of_measurement": "%",
            "icon": "mdi:speedometer",
        });
        self.announce(&mut messages, "number", SPEED, config);
        let speed = (state.shared.speed * 100.0).round();
        messages.insert(self.topic(SPEED, "state"), speed.to_string());

        let config = json!({
            "name": self.say("Synchroniser tous les appareils", "Sync all devices"),
            "icon": "mdi:sync",
        });
        self.announce(&mut messages, "button", SYNC, config);
        messages
    }

    /// Adds what every entity needs, then the message that makes it appear.
    fn announce(&self, messages: &mut Messages, component: &str, entity: &str, mut config: Value) {
        config["unique_id"] = json!(format!("prism_{}_{entity}", self.node));
        config["command_topic"] = json!(self.topic(entity, "set"));
        config["availability_topic"] = json!(self.status_topic());
        config["device"] = json!({
            "identifiers": [format!("prism_{}", self.node)],
            "name": "Prism",
            "model": self.computer,
            "sw_version": self.version,
        });
        config["origin"] = json!({
            "name": "Prism",
            "sw_version": self.version,
            "support_url": env!("CARGO_PKG_REPOSITORY"),
        });
        messages.insert(self.discovery(component, entity), config.to_string());
    }

    /// The same names as in the window.
    fn device_name(&self, device: &DeviceInfo) -> String {
        match device.id.strip_prefix("aura-header-") {
            Some(number) => format!("{} {number}", self.say("Prise ARGB", "ARGB header")),
            None => device.name.clone(),
        }
    }

    fn effect_name(&self, effect: Effect) -> &'static str {
        EFFECTS
            .iter()
            .find(|(candidate, ..)| *candidate == effect)
            .map_or("", |(_, fr, en)| self.say(fr, en))
    }

    /// The effects, then the modes the user saved.
    fn effect_list<'a>(&self, state: &'a LightingState) -> Vec<&'a str> {
        let mut list: Vec<&str> = EFFECTS.iter().map(|(_, fr, en)| self.say(fr, en)).collect();
        for mode in &state.modes {
            if !list.contains(&mode.name.as_str()) {
                list.push(&mode.name);
            }
        }
        list
    }

    fn light_state(&self, on: bool, lighting: &Lighting, state: &LightingState) -> Value {
        let on = on && lighting.brightness > 0.0;
        let mode = state.modes.iter().find(|mode| mode.lighting == *lighting);
        let effect = mode.map_or(self.effect_name(lighting.effect), |mode| &mode.name);
        let Rgb { r, g, b } = lighting.color;
        json!({
            "state": if on { "ON" } else { "OFF" },
            "brightness": (lighting.brightness * 255.0).round().max(1.0) as u8,
            "color_mode": "rgb",
            "color": { "r": r, "g": g, "b": b },
            "effect": effect,
        })
    }

    /// Carries out a command. Anything unknown is ignored.
    pub fn apply(
        &self,
        state: &mut LightingState,
        devices: &[DeviceInfo],
        target: &str,
        payload: &[u8],
    ) {
        match target {
            SYNC => {
                state.overrides.clear();
                return;
            }
            SPEED => {
                let speed = std::str::from_utf8(payload)
                    .ok()
                    .and_then(|text| text.trim().parse::<f32>().ok());
                if let Some(speed) = speed {
                    state.shared.speed = speed / 100.0;
                }
                return;
            }
            _ => {}
        }
        let Ok(command) = serde_json::from_slice::<Command>(payload) else {
            return;
        };
        let device = devices.iter().find(|device| slug(&device.id) == target);
        if device.is_none() && target != ALL {
            return;
        }

        let on = command.state.as_deref() != Some("OFF");
        let before = match device {
            Some(device) => state.overrides.get(&device.id).unwrap_or(&state.shared),
            None => &state.shared,
        };
        let after = self.changed(before, &command, on, state);
        let details = after != *before;
        match device {
            Some(device) => {
                if details {
                    state.overrides.insert(device.id.clone(), after);
                }
                let all = devices.iter().map(|device| device.id.as_str());
                state.set_device_power(&device.id, on, all);
            }
            None => {
                state.shared = after;
                state.power = on;
                // Changing a colour leaves the devices that are off alone, but
                // turning everything on means everything.
                let plain = command.brightness.is_none()
                    && command.color.is_none()
                    && command.effect.is_none();
                if on && plain {
                    state.off.clear();
                }
            }
        }
    }

    fn changed(
        &self,
        before: &Lighting,
        command: &Command,
        on: bool,
        state: &LightingState,
    ) -> Lighting {
        let mut lighting = before.clone();
        if let Some(name) = &command.effect {
            self.choose_effect(&mut lighting, name, state);
        }
        if let Some(Color { r, g, b }) = command.color {
            lighting.color = Rgb::new(r as u8, g as u8, b as u8);
            // These two only move through several colours.
            if matches!(lighting.effect, Effect::Cycle | Effect::Spectrum) {
                lighting.effect = Effect::Static;
            }
            lighting.source = Some(Source::Single);
        }
        if let Some(brightness) = command.brightness {
            lighting.brightness = brightness / 255.0;
        } else if on && lighting.brightness <= 0.0 {
            lighting.brightness = Lighting::default().brightness;
        }
        lighting
    }

    fn choose_effect(&self, lighting: &mut Lighting, name: &str, state: &LightingState) {
        let named = |french: bool| {
            EFFECTS
                .iter()
                .find(|(_, fr, en)| name == if french { *fr } else { *en })
                .map(|(effect, ..)| *effect)
        };
        let mode = state.modes.iter().find(|mode| mode.name == name);
        let effect = match (named(self.french), mode) {
            (Some(effect), _) => effect,
            (None, Some(mode)) => {
                *lighting = mode.lighting.clone();
                return;
            }
            // Automations keep working when the language of Windows changes.
            (None, None) => match named(!self.french) {
                Some(effect) => effect,
                None => return,
            },
        };
        lighting.effect = effect;
        lighting.source = None;
    }
}

/// Keeps the characters that Home Assistant accepts in a topic.
fn slug(id: &str) -> String {
    let allowed = |c: char| c.is_ascii_alphanumeric() || c == '-' || c == '_';
    id.chars()
        .map(|c| if allowed(c) { c } else { '_' })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use prism_core::{demo::DemoProvider, CustomMode, Provider};

    fn identity() -> Identity {
        Identity {
            node: "test".into(),
            computer: "PC".into(),
            version: "1.2.3".into(),
            french: true,
        }
    }

    fn devices() -> Vec<DeviceInfo> {
        let found = DemoProvider.detect().unwrap().devices;
        found.iter().map(|device| device.info().clone()).collect()
    }

    fn after(state: &LightingState, target: &str, payload: &str) -> LightingState {
        let mut state = state.clone();
        identity().apply(&mut state, &devices(), target, payload.as_bytes());
        state
    }

    fn light(state: &LightingState, entity: &str) -> Value {
        let messages = identity().messages(state, &devices());
        serde_json::from_str(&messages[&format!("prism/test/{entity}/state")]).unwrap()
    }

    #[test]
    fn announces_one_light_per_device_and_one_for_all() {
        let messages = identity().messages(&LightingState::default(), &devices());
        let lights = messages
            .keys()
            .filter(|topic| topic.starts_with("homeassistant/light/prism_test/"))
            .count();
        assert_eq!(lights, devices().len() + 1);
        assert_eq!(messages["prism/test/status"], "online");
        let config = &messages["homeassistant/light/prism_test/all/config"];
        let config: Value = serde_json::from_str(config).unwrap();
        assert_eq!(config["command_topic"], "prism/test/all/set");
        assert_eq!(identity().target("prism/test/all/set"), Some(ALL));
        assert_eq!(identity().target("prism/other/all/set"), None);
    }

    #[test]
    fn a_colour_replaces_the_rainbow_but_keeps_other_effects() {
        let start = LightingState::default();
        let red = r#"{"state":"ON","color":{"r":255,"g":0,"b":0}}"#;
        let state = after(&start, "all", red);
        assert_eq!(state.shared.effect, Effect::Static);
        assert_eq!(state.shared.color, Rgb::new(255, 0, 0));

        let state = after(&start, "all", r#"{"state":"ON","effect":"Vague"}"#);
        let state = after(&state, "all", red);
        assert_eq!(state.shared.effect, Effect::Wave);
        assert_eq!(light(&state, "all")["effect"], "Vague");
    }

    #[test]
    fn a_device_changes_alone_until_synced() {
        let id = devices()[0].id.clone();
        let start = LightingState::default();
        let state = after(&start, &id, r#"{"state":"ON","brightness":128}"#);
        assert_eq!(state.shared, start.shared);
        assert_eq!(light(&state, &id)["brightness"], 128);

        // Turning it off does not detach it from the others.
        let off = after(&start, &id, r#"{"state":"OFF"}"#);
        assert!(off.overrides.is_empty());
        assert_eq!(light(&off, &id)["state"], "OFF");
        assert_eq!(light(&off, "all")["state"], "ON");
        assert_eq!(after(&off, "all", r#"{"state":"ON"}"#), start);

        assert_eq!(after(&state, "sync", "PRESS"), start);
    }

    #[test]
    fn offers_the_saved_modes() {
        let mut start = LightingState::default();
        let lighting = Lighting {
            effect: Effect::Fire,
            brightness: 0.2,
            ..Default::default()
        };
        start.modes.push(CustomMode {
            name: "Nuit".into(),
            lighting: lighting.clone(),
        });
        let state = after(&start, "all", r#"{"state":"ON","effect":"Nuit"}"#);
        assert_eq!(state.shared, lighting);
        assert_eq!(light(&state, "all")["effect"], "Nuit");
        // The English name works on a French PC.
        let state = after(&start, "all", r#"{"state":"ON","effect":"Comet"}"#);
        assert_eq!(state.shared.effect, Effect::Comet);
    }

    #[test]
    fn tells_the_card_what_home_assistant_cannot_show() {
        let id = devices()[0].id.clone();
        let mut state = LightingState::default();
        state.shared.palette = vec![Rgb::new(1, 2, 3)];
        state.overrides.insert(id.clone(), Lighting::default());
        let messages = identity().messages(&state, &devices());
        let details = |entity: &str| -> Value {
            let message = &messages[&format!("prism/test/{entity}/attributes")];
            serde_json::from_str::<Value>(message).unwrap()["prism"].clone()
        };
        assert_eq!(details("all")["lighting"]["palette"], json!([[1, 2, 3]]));
        assert_eq!(details(&id)["kind"], "motherboard");
        assert_eq!(details(&id)["synced"], false);
        assert_eq!(details("demo-gpu")["synced"], true);
    }

    #[test]
    fn turning_on_always_gives_light() {
        let mut start = LightingState::default();
        start.shared.brightness = 0.0;
        assert_eq!(light(&start, "all")["state"], "OFF");
        let state = after(&start, "all", r#"{"state":"ON"}"#);
        assert_eq!(light(&state, "all")["state"], "ON");
    }

    #[test]
    fn ignores_what_it_does_not_understand() {
        let start = LightingState::default();
        for (target, payload) in [
            ("all", "nonsense"),
            ("unknown", r#"{"state":"OFF"}"#),
            ("speed", "fast"),
            ("all", r#"{"state":"ON","effect":"Unknown"}"#),
        ] {
            assert_eq!(after(&start, target, payload), start);
        }
        assert_eq!(after(&start, "speed", "70").shared.speed, 0.7);
    }
}
