use super::*;

impl Shared {
    pub fn toggle_notifications(&self) -> bool {
        let mut enabled = false;
        self.update_config(|config| {
            enabled = !config.enabled(Setting::Notifications);
            config.set_enabled(Setting::Notifications, enabled);
        });
        enabled
    }

    pub fn toggle_startup(&self) -> bool {
        if !autostart::supported() {
            return autostart::is_enabled();
        }
        let next = !autostart::is_enabled();
        if autostart::set_enabled(next) {
            next
        } else {
            autostart::is_enabled()
        }
    }
}
