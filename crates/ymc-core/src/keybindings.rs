use std::collections::HashMap;

pub fn default_keybindings() -> HashMap<&'static str, Vec<&'static str>> {
    HashMap::from([
        ("quit", vec!["q"]),
        ("help", vec!["?"]),
        ("search", vec!["/"]),
        ("play_pause", vec![" ", "k", "media_play_pause"]),
        ("play", vec!["media_play"]),
        ("pause", vec!["media_pause"]),
        ("next", vec!["n", "right", "media_next"]),
        ("previous", vec!["b", "left", "media_previous"]),
        ("volume_up", vec!["=", "+", "up"]),
        ("volume_down", vec!["-", "down"]),
        ("seek_back", vec!["j", "media_rewind"]),
        ("seek_forward", vec!["l", "media_fast_forward"]),
        ("toggle_mute", vec!["m"]),
        ("toggle_queue", vec!["shift+q"]),
        ("shuffle", vec!["shift+s"]),
        ("repeat", vec!["r"]),
        ("toggle_favorite", vec!["f"]),
        ("favorites_view", vec!["shift+f"]),
        ("playlists_view", vec!["shift+p"]),
        ("history", vec!["shift+h"]),
        ("settings", vec![","]),
        ("stats", vec!["o"]),
        // `l` seeks forward, so lyrics moved to Shift+L.
        ("lyrics", vec!["shift+l"]),
        ("ai_chat", vec!["a"]),
    ])
}

pub fn resolve_keybinding(
    action: &str,
    custom: Option<&HashMap<String, Vec<String>>>,
) -> Vec<String> {
    if let Some(map) = custom {
        if let Some(keys) = map.get(action) {
            return keys.clone();
        }
    }
    default_keybindings()
        .get(action)
        .map(|keys| keys.iter().map(|k| (*k).to_string()).collect())
        .unwrap_or_default()
}

pub fn theme_is_dark(theme: &str, system_dark: bool) -> bool {
    match theme {
        "light" => false,
        "dark" | "midnight" | "matrix" => true,
        _ => system_dark,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn custom_overrides_defaults() {
        let mut custom = HashMap::new();
        custom.insert("next".into(), vec!["j".into()]);
        assert_eq!(
            resolve_keybinding("next", Some(&custom)),
            vec!["j".to_string()]
        );
        assert_eq!(
            resolve_keybinding("previous", Some(&custom)),
            vec![
                "b".to_string(),
                "left".to_string(),
                "media_previous".to_string()
            ]
        );
    }

    #[test]
    fn media_defaults_include_seek_mute_and_queue() {
        let defaults = default_keybindings();
        assert_eq!(
            defaults.get("play_pause").map(Vec::as_slice),
            Some([" ", "k", "media_play_pause"].as_slice())
        );
        assert_eq!(
            defaults.get("seek_back").map(Vec::as_slice),
            Some(["j", "media_rewind"].as_slice())
        );
        assert_eq!(
            defaults.get("seek_forward").map(Vec::as_slice),
            Some(["l", "media_fast_forward"].as_slice())
        );
        assert_eq!(
            defaults.get("toggle_mute").map(Vec::as_slice),
            Some(["m"].as_slice())
        );
        assert_eq!(
            defaults.get("toggle_queue").map(Vec::as_slice),
            Some(["shift+q"].as_slice())
        );
        assert_eq!(
            defaults.get("lyrics").map(Vec::as_slice),
            Some(["shift+l"].as_slice())
        );
        assert!(defaults
            .get("volume_up")
            .is_some_and(|keys| keys.contains(&"up")));
        assert!(defaults
            .get("volume_down")
            .is_some_and(|keys| keys.contains(&"down")));
    }

    #[test]
    fn named_themes() {
        assert!(!theme_is_dark("light", true));
        assert!(theme_is_dark("matrix", false));
    }
}
