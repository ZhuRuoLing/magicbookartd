use serde::Deserialize;

#[derive(Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Config {
    pub touchpad_slider: TouchpadSlider,
    pub camera_notifications: CameraNotifications,
}

#[derive(Debug, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct CameraNotifications {
    pub enabled: bool,
}

impl Default for CameraNotifications {
    fn default() -> Self {
        Self { enabled: true }
    }
}

#[derive(Debug, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct TouchpadSlider {
    pub enabled: bool,
    pub swap_left_right: bool,
}

impl Default for TouchpadSlider {
    fn default() -> Self {
        Self {
            enabled: true,
            swap_left_right: false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn defaults_and_validation() {
        let defaults: Config = toml::from_str("").unwrap();
        assert!(defaults.touchpad_slider.enabled);
        assert!(!defaults.touchpad_slider.swap_left_right);
        assert!(defaults.camera_notifications.enabled);
        let config: Config =
            toml::from_str("[touchpad_slider]\nenabled=false\nswap_left_right=true").unwrap();
        assert!(!config.touchpad_slider.enabled);
        assert!(config.touchpad_slider.swap_left_right);
        assert!(toml::from_str::<Config>("[touchpad_slider]\nswap=true").is_err());
        let config: Config = toml::from_str("[camera_notifications]\nenabled=false").unwrap();
        assert!(!config.camera_notifications.enabled);
        assert!(toml::from_str::<Config>("[unknown]").is_err());
    }
}
