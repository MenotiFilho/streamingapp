//! Whether this session can have the picture inside the Host's window.

/// The variable that asks for mpv's own window instead: a way out for a person
/// whose compositor does not get along with the proxy, and what the Host starts
/// itself again with when the proxy fails.
pub const OWN_WINDOW: &str = "STREAMINGAPP_OWN_WINDOW";

/// The compositor to put the proxy in front of, where there is one to.
///
/// `None` leaves the Host as it is without this crate: an X11 session, a person
/// who asked GTK for another backend, or one who asked for mpv's own window.
pub fn upstream(variable: impl Fn(&str) -> Option<String>) -> Option<String> {
    let set = |name: &str| variable(name).filter(|value| !value.is_empty());

    if set(OWN_WINDOW).is_some() {
        return None;
    }
    // GTK reads a list and takes the first that opens. Anything before
    // `wayland` may win, and a window that is not on Wayland holds no layer.
    if let Some(backends) = set("GDK_BACKEND") {
        if !matches!(backends.split(',').next(), Some("wayland" | "*")) {
            return None;
        }
    }
    set("WAYLAND_DISPLAY")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chosen(variables: &[(&str, &str)]) -> Option<String> {
        upstream(|name| {
            variables
                .iter()
                .find(|(key, _)| *key == name)
                .map(|(_, value)| (*value).to_owned())
        })
    }

    #[test]
    fn a_wayland_session_is_proxied() {
        assert_eq!(
            chosen(&[("WAYLAND_DISPLAY", "wayland-0")]),
            Some("wayland-0".to_owned())
        );
    }

    #[test]
    fn an_x11_session_is_left_alone() {
        assert_eq!(chosen(&[("DISPLAY", ":0")]), None);
        assert_eq!(chosen(&[("WAYLAND_DISPLAY", "")]), None);
    }

    #[test]
    fn gtk_asked_for_another_backend_is_left_alone() {
        let on = |backend| chosen(&[("WAYLAND_DISPLAY", "w"), ("GDK_BACKEND", backend)]);

        assert_eq!(on("x11"), None);
        assert_eq!(on("x11,wayland"), None);
        assert_eq!(on("wayland"), Some("w".to_owned()));
        assert_eq!(on("wayland,x11"), Some("w".to_owned()));
        assert_eq!(on(""), Some("w".to_owned()));
    }

    #[test]
    fn a_person_can_ask_for_mpvs_own_window() {
        assert_eq!(chosen(&[("WAYLAND_DISPLAY", "w"), (OWN_WINDOW, "1")]), None);
    }
}
