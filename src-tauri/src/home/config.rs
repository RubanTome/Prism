//! How to reach the MQTT broker, saved next to the lighting.

use serde::{Deserialize, Serialize};
use std::{
    fs,
    hash::{BuildHasher, Hasher, RandomState},
    io,
    path::Path,
};
use windows::Win32::{
    Foundation::{LocalFree, HLOCAL},
    Security::Cryptography::{
        CryptProtectData, CryptUnprotectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB,
    },
};

pub const DEFAULT_PORT: u16 = 1883;

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub enabled: bool,
    pub host: String,
    pub port: u16,
    pub username: String,
    /// Encrypted by Windows for this user, in hexadecimal.
    password: String,
    /// Tells this PC apart from others on the same broker. Never changes, because
    /// Home Assistant recognises the lights by it.
    pub node: String,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            enabled: false,
            host: String::new(),
            port: DEFAULT_PORT,
            username: String::new(),
            password: String::new(),
            // The standard library seeds this at random, which is enough for a name.
            node: format!("{:016x}", RandomState::new().build_hasher().finish()),
        }
    }
}

impl Config {
    /// Falls back to the defaults when the file is missing or unreadable.
    pub fn load(path: &Path) -> Self {
        fs::read(path)
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default()
    }

    pub fn save(&self, path: &Path) -> io::Result<()> {
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir)?;
        }
        let temporary = path.with_extension("tmp");
        fs::write(&temporary, serde_json::to_vec_pretty(self)?)?;
        fs::rename(temporary, path)
    }

    pub fn has_password(&self) -> bool {
        !self.password.is_empty()
    }

    /// Empty when there is none, or when it was saved by another Windows user.
    pub fn password(&self) -> String {
        from_hex(&self.password)
            .and_then(|secret| crypt(&secret, false).ok())
            .and_then(|bytes| String::from_utf8(bytes).ok())
            .unwrap_or_default()
    }

    pub fn set_password(&mut self, password: &str) -> Result<(), String> {
        self.password = if password.is_empty() {
            String::new()
        } else {
            let secret = crypt(password.as_bytes(), true).map_err(|e| e.to_string())?;
            secret.iter().map(|byte| format!("{byte:02x}")).collect()
        };
        Ok(())
    }
}

/// Keeps the name or address out of what people paste, such as a full link.
pub fn clean_host(text: &str) -> String {
    let text = text.trim();
    let text = text.split_once("://").map_or(text, |(_, rest)| rest);
    let text = text.split('/').next().unwrap_or_default();
    match text.split_once(':') {
        // More than one colon is an IPv6 address.
        Some((host, port)) if !port.contains(':') => host.into(),
        _ => text.trim_matches(['[', ']']).into(),
    }
}

fn from_hex(text: &str) -> Option<Vec<u8>> {
    let digits: Option<Vec<u8>> = text
        .chars()
        .map(|c| c.to_digit(16).map(|digit| digit as u8))
        .collect();
    let digits = digits.filter(|digits| !digits.is_empty() && digits.len() % 2 == 0)?;
    Some(
        digits
            .chunks(2)
            .map(|pair| pair[0] << 4 | pair[1])
            .collect(),
    )
}

/// Encrypts or decrypts with the key Windows keeps for the current user.
fn crypt(data: &[u8], protect: bool) -> windows::core::Result<Vec<u8>> {
    let input = CRYPT_INTEGER_BLOB {
        cbData: data.len() as u32,
        pbData: data.as_ptr().cast_mut(),
    };
    let mut output = CRYPT_INTEGER_BLOB::default();
    // SAFETY: Windows only reads `input`, and allocates `output`, which is copied
    // before it is freed.
    unsafe {
        let flags = CRYPTPROTECT_UI_FORBIDDEN;
        if protect {
            CryptProtectData(&input, None, None, None, None, flags, &mut output)?;
        } else {
            CryptUnprotectData(&input, None, None, None, None, flags, &mut output)?;
        }
        let bytes = std::slice::from_raw_parts(output.pbData, output.cbData as usize).to_vec();
        LocalFree(Some(HLOCAL(output.pbData.cast())));
        Ok(bytes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saves_the_password_encrypted() {
        let dir = std::env::temp_dir().join(format!("prism-home-{}", std::process::id()));
        let path = dir.join("home-assistant.json");
        let mut config = Config::load(&path);
        assert!(!config.has_password());
        config.set_password("sésame").unwrap();
        config.save(&path).unwrap();

        assert!(!fs::read_to_string(&path).unwrap().contains("sésame"));
        let loaded = Config::load(&path);
        assert_eq!(loaded.password(), "sésame");
        assert_eq!(loaded.node, config.node);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn accepts_a_pasted_link_as_host() {
        assert_eq!(clean_host(" http://192.0.2.5:8123/lovelace "), "192.0.2.5");
        assert_eq!(clean_host("homeassistant.local"), "homeassistant.local");
        assert_eq!(clean_host("[2001:db8::5]"), "2001:db8::5");
    }
}
