//! What Prism and Home Assistant say to each other, without the connection.
//!
//! Lights use the JSON schema of the MQTT integration:
//! https://www.home-assistant.io/integrations/light.mqtt/#json-schema
//! The attributes are for the dashboard card in src/card.

use prism_core::{
    screen::Reading, Content, DeviceInfo, Effect, Lighting, LightingState, Rgb, ScreenState,
    ScreenStatus, Source,
};
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::BTreeMap;

/// Topic to retained message.
pub type Messages = BTreeMap<String, String>;
/// Topic to the screen that holds the picture, and the number of the picture.
pub type Pictures = BTreeMap<String, (String, u32)>;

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

const CONTENTS: [(Content, &str, &str); 4] = [
    (Content::Readings, "Infos", "Readings"),
    (Content::Picture, "Image", "Picture"),
    (Content::Mascot, "Mascotte", "Mascot"),
    (Content::Cycle, "Alterner", "Take turns"),
];
const SCREEN_OFF: (&str, &str) = ("Éteint", "Off");
/// Home Assistant writes each step of an upload to its disk.
const UPLOAD_STEPS: f32 = 20.0;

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
    pub fn messages(
        &self,
        state: &LightingState,
        devices: &[DeviceInfo],
        screens: &[ScreenStatus],
    ) -> Messages {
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
        for screen in screens {
            let device = devices.iter().find(|device| device.id == screen.info.id);
            let name = device.map_or(screen.info.id.clone(), |device| self.device_name(device));
            self.announce_screen(&mut messages, screen, &name);
        }
        messages
    }

    /// A list that says what the screen shows, a temperature and the picture.
    fn announce_screen(&self, messages: &mut Messages, screen: &ScreenStatus, name: &str) {
        let ScreenStatus { info, state, .. } = screen;
        let entity = screen_entity(&info.id);
        let named = |content: &Content| {
            let (_, fr, en) = CONTENTS.iter().find(|(c, ..)| c == content)?;
            Some(self.say(fr, en))
        };
        let off = self.say(SCREEN_OFF.0, SCREEN_OFF.1);
        let mut options: Vec<&str> = info.contents.iter().filter_map(named).collect();
        if info.can_turn_off {
            options.push(off);
        }
        let config = json!({
            "name": format!("{} {name}", self.say("Écran LCD", "LCD screen")),
            "state_topic": self.topic(&entity, "state"),
            "json_attributes_topic": self.topic(&entity, "attributes"),
            "options": options,
            "icon": "mdi:monitor-small",
        });
        self.announce(messages, "select", &entity, config);
        // Nobody knows what an untouched screen shows.
        let shown = match (screen.configured, state.on) {
            (false, _) => "None",
            (true, false) => off,
            (true, true) => named(&state.content).unwrap_or("None"),
        };
        messages.insert(self.topic(&entity, "state"), shown.into());
        let details = json!({ "prism": {
            "set": self.topic(&entity, "set"),
            "info": info,
            "state": state,
            "configured": screen.configured,
            "picture": screen.picture,
            "progress": screen.progress.map(|p| (p * UPLOAD_STEPS).floor() / UPLOAD_STEPS),
            "error": screen.error,
        }});
        messages.insert(self.topic(&entity, "attributes"), details.to_string());

        let readings = format!("{}_readings", slug(&info.id));
        let config = json!({
            "name": format!("{} {name}", self.say("Température", "Temperature")),
            "state_topic": self.topic(&readings, "state"),
            "json_attributes_topic": self.topic(&readings, "attributes"),
            "device_class": "temperature",
            "state_class": "measurement",
            "unit_of_measurement": "°C",
        });
        self.announce(messages, "sensor", &readings, config);
        let temperature = screen.readings.get(&Reading::Temperature);
        let temperature = temperature.map_or("None".into(), u32::to_string);
        messages.insert(self.topic(&readings, "state"), temperature);
        let values = json!({ "prism": { "readings": screen.readings } });
        messages.insert(self.topic(&readings, "attributes"), values.to_string());

        if screen.picture.is_some() {
            let picture = picture_entity(&info.id);
            let config = json!({
                "name": format!("{} {name}", self.say("Image", "Picture")),
                "image_topic": self.topic(&picture, "state"),
                "content_type": "image/bmp",
            });
            self.announce(messages, "image", &picture, config);
        }
    }

    /// Apart from the messages, because they are too large to be kept.
    pub fn pictures(&self, screens: &[ScreenStatus]) -> Pictures {
        let known = screens.iter().filter_map(|screen| {
            let (id, picture) = (&screen.info.id, screen.picture.as_ref()?);
            let topic = self.topic(&picture_entity(id), "state");
            Some((topic, (id.clone(), picture.number)))
        });
        known.collect()
    }

    /// The screen a command is for.
    pub fn screen<'a>(
        &self,
        screens: &'a [ScreenStatus],
        target: &str,
    ) -> Option<&'a ScreenStatus> {
        let mut screens = screens.iter();
        screens.find(|screen| screen_entity(&screen.info.id) == target)
    }

    /// What a screen becomes with a command: a name from the list, or from the
    /// card the settings that change. None when it makes no sense.
    pub fn screen_state(&self, screen: &ScreenStatus, payload: &[u8]) -> Option<ScreenState> {
        let text = std::str::from_utf8(payload).ok()?;
        if let Ok(Value::Object(changes)) = serde_json::from_str(text) {
            let mut state = serde_json::to_value(&screen.state).ok()?;
            state.as_object_mut()?.extend(changes);
            return serde_json::from_value(state).ok();
        }
        let mut state = screen.state.clone();
        // Both languages, so that automations survive a change.
        if text == SCREEN_OFF.0 || text == SCREEN_OFF.1 {
            state.on = false;
            return Some(state);
        }
        let wanted = CONTENTS
            .iter()
            .find(|(_, fr, en)| text == *fr || text == *en);
        state.content = wanted.map(|(content, ..)| *content)?;
        state.on = true;
        let possible = screen.info.contents.contains(&state.content);
        possible.then_some(state)
    }

    /// Adds what every entity needs, then the message that makes it appear.
    fn announce(&self, messages: &mut Messages, component: &str, entity: &str, mut config: Value) {
        config["unique_id"] = json!(format!("prism_{}_{entity}", self.node));
        if !matches!(component, "sensor" | "image") {
            config["command_topic"] = json!(self.topic(entity, "set"));
        }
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

fn screen_entity(id: &str) -> String {
    format!("{}_screen", slug(id))
}

fn picture_entity(id: &str) -> String {
    format!("{}_picture", slug(id))
}

/// The first frame of a picture as a BMP file, which holds the pixels as they are.
pub fn bitmap(width: u16, height: u16, pixels: &[u8]) -> Option<Vec<u8>> {
    /// Both headers, then which bits are red, green and blue.
    const START: u32 = 14 + 40 + 12;
    const BY_MASKS: u32 = 3;
    // Rows must fill whole groups of 4 bytes.
    if !width.is_multiple_of(2) {
        return None;
    }
    let pixels = pixels.get(..usize::from(width) * usize::from(height) * 2)?;
    let size = pixels.len() as u32;
    let mut file = Vec::with_capacity(START as usize + pixels.len());
    file.extend(b"BM");
    for value in [START + size, 0, START, 40, width.into()] {
        file.extend(value.to_le_bytes());
    }
    // Negative: from the top.
    file.extend((-i32::from(height)).to_le_bytes());
    file.extend(1u16.to_le_bytes());
    file.extend(16u16.to_le_bytes());
    for value in [BY_MASKS, size, 0, 0, 0, 0, 0xF800, 0x07E0, 0x001F] {
        file.extend(value.to_le_bytes());
    }
    file.extend(pixels);
    Some(file)
}

#[cfg(test)]
mod tests {
    use super::*;
    use prism_core::{demo::DemoProvider, screen::PictureStatus, CustomMode, Provider};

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
        let messages = identity().messages(state, &devices(), &[]);
        serde_json::from_str(&messages[&format!("prism/test/{entity}/state")]).unwrap()
    }

    #[test]
    fn announces_one_light_per_device_and_one_for_all() {
        let messages = identity().messages(&LightingState::default(), &devices(), &[]);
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

    fn screens() -> Vec<ScreenStatus> {
        let found = DemoProvider.detect().unwrap().screens;
        let status = |info| ScreenStatus {
            info,
            state: ScreenState::default(),
            configured: true,
            picture: None,
            progress: None,
            error: None,
            readings: [(Reading::Temperature, 51)].into(),
        };
        found.iter().map(|s| status(s.info().clone())).collect()
    }

    #[test]
    fn a_screen_brings_its_choices_its_readings_and_its_picture() {
        let mut screens = screens();
        screens[0].picture = Some(PictureStatus {
            frames: 1,
            delay: 0,
            sent: true,
            number: 4,
        });
        screens[1].configured = false;
        let messages = identity().messages(&LightingState::default(), &devices(), &screens);
        let read = |topic: &str| -> Value { serde_json::from_str(&messages[topic]).unwrap() };
        let config = read("homeassistant/select/prism_test/demo-gpu_screen/config");
        assert_eq!(
            config["options"],
            json!(["Infos", "Image", "Mascotte", "Alterner", "Éteint"])
        );
        assert_eq!(messages["prism/test/demo-gpu_screen/state"], "Infos");
        assert_eq!(messages["prism/test/demo-cooler_screen/state"], "None");
        assert_eq!(messages["prism/test/demo-gpu_readings/state"], "51");
        let details = read("prism/test/demo-gpu_screen/attributes");
        assert_eq!(details["prism"]["info"]["width"], 320);
        assert_eq!(details["prism"]["set"], "prism/test/demo-gpu_screen/set");
        assert!(messages.contains_key("homeassistant/image/prism_test/demo-gpu_picture/config"));
        assert!(!messages.contains_key("homeassistant/image/prism_test/demo-cooler_picture/config"));
        let expected = (
            "prism/test/demo-gpu_picture/state".into(),
            ("demo-gpu".into(), 4),
        );
        assert_eq!(identity().pictures(&screens), Pictures::from([expected]));
    }

    #[test]
    fn a_screen_obeys_the_list_and_the_card() {
        let screens = screens();
        let identity = identity();
        let gpu = identity.screen(&screens, "demo-gpu_screen").unwrap();
        let cooler = identity.screen(&screens, "demo-cooler_screen").unwrap();
        assert!(identity.screen(&screens, "demo-gpu").is_none());
        let after = |screen, payload: &str| identity.screen_state(screen, payload.as_bytes());
        assert_eq!(after(gpu, "Mascot").unwrap().content, Content::Mascot);
        assert!(!after(gpu, "Éteint").unwrap().on);
        // The cooler has no character.
        assert_eq!(after(cooler, "Mascotte"), None);
        assert_eq!(after(gpu, "nonsense"), None);

        let state = after(gpu, r#"{"look":2,"place":[10,20]}"#).unwrap();
        assert_eq!((state.look, state.place), (2, [10, 20]));
        assert_eq!(state.readings, gpu.state.readings);
        assert_eq!(after(gpu, r#"{"look":-1}"#), None);
        assert_eq!(after(gpu, r#"{"content":"unknown"}"#), None);
    }

    #[test]
    fn a_picture_becomes_a_file() {
        let file = bitmap(2, 1, &[1, 2, 3, 4, 9, 9]).unwrap();
        assert_eq!(&file[..2], b"BM");
        assert_eq!(file.len(), 70);
        assert_eq!(file[2..6], 70u32.to_le_bytes());
        assert_eq!(file[10..14], 66u32.to_le_bytes());
        assert_eq!(file[22..26], (-1i32).to_le_bytes());
        assert_eq!(file[66..], [1, 2, 3, 4]);
        assert!(bitmap(2, 2, &[0; 6]).is_none());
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
        let messages = identity().messages(&state, &devices(), &[]);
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
