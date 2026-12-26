//! Core of Prism: everything that does not depend on a user interface.

pub mod audio;
pub mod color;
pub mod demo;
pub mod device;
pub mod drivers;
pub mod effect;
pub mod engine;
pub mod scan;
pub mod screen;

pub use color::{ColorOrder, Rgb};
pub use device::{Device, DeviceError, DeviceInfo, DeviceKind, Provider, Zone};
pub use effect::{Effect, Lighting, Source};
pub use engine::{CustomMode, Engine, LightingState};
pub use screen::{Content, News, Screen, ScreenState, ScreenStatus, Screens};
