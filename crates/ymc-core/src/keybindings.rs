use std::collections::HashMap;

pub fn default_keybindings() -> HashMap<&'static str, Vec<&'static str>> {
    HashMap::from([
        ("quit", vec!["q"]),
        ("help", vec!["?"]),
        ("search", vec!["/"]),
        ("play_pause", vec![" "]),
        ("next", vec!["n", "right"]),
        ("previous", vec!["b", "left"]),
        ("volume_up", vec!["=", "+"]),
        ("volume_down", vec!["-"]),
        ("shuffle", vec!["shift+s"]),
        ("repeat", vec!["r"]),
        ("toggle_favorite", vec!["f"]),
        ("favorites_view", vec!["shift+f"]),
        ("playlists_view", vec!["shift+p"]),
        ("history", vec!["shift+h"]),
        ("settings", vec![","]),
        ("stats", vec!["o"]),
        ("lyrics", vec!["l"]),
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
            vec!["b".to_string(), "left".to_string()]
        );
    }

    #[test]
    fn named_themes() {
        assert!(!theme_is_dark("light", true));
        assert!(theme_is_dark("matrix", false));
    }
}
