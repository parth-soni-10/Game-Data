//! User-editable game detection rules.
//!
//! A rule names one executable file, for example `hollow_knight.exe`. While
//! the rule is active, a running process with that executable name is tracked
//! as a game even when the built-in detector does not know it. The built-in
//! detection rules are not changed; an explicit "not a game" rule or a
//! built-in non-game still wins over a user rule.

use serde::{Deserialize, Serialize};

fn is_false(value: &bool) -> bool {
    !*value
}

/// One executable name from the user's Settings list.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct UserGameRule {
    /// Lower-case executable file name, for example `hollow_knight.exe`.
    pub exe: String,
    /// Display title shown in the list and on the session.
    pub name: String,
    /// A paused rule stays in the list but does not track the app.
    #[serde(skip_serializing_if = "is_false")]
    pub paused: bool,
}

fn capitalise_word(word: &str) -> String {
    if word.chars().any(|ch| ch.is_uppercase()) {
        return word.to_string();
    }
    let mut chars = word.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
        None => String::new(),
    }
}

/// A readable game title from the executable name the user typed.
/// `hollow_knight.exe` becomes "Hollow Knight"; `MyGame.exe` becomes "MyGame".
pub fn display_name_from_exe(input: &str) -> String {
    let raw = input.trim().trim_matches('"');
    let file = raw.rsplit(['\\', '/']).next().unwrap_or(raw).trim();
    let stem = match file.rsplit_once('.') {
        Some((stem, ext)) if ext.eq_ignore_ascii_case("exe") => stem,
        _ => file,
    };
    let words = stem
        .split(['_', '-', ' '])
        .map(str::trim)
        .filter(|word| !word.is_empty())
        .map(capitalise_word)
        .collect::<Vec<_>>();
    if words.is_empty() {
        return String::new();
    }
    words.join(" ")
}

/// Normalise one typed executable name or path. A bare name gets `.exe`
/// added, a path keeps only its file name, and the result is lower case.
pub fn normalize_exe_input(input: &str) -> Option<String> {
    let exe = crate::apprules::exe_name(input);
    if exe.is_empty() {
        return None;
    }
    let exe = if exe.contains('.') {
        exe
    } else {
        format!("{exe}.exe")
    };
    let stem = exe.strip_suffix(".exe").unwrap_or(&exe);
    if stem.is_empty() || exe.chars().count() > 120 {
        return None;
    }
    Some(exe)
}

/// Build a rule from one typed name or path, with a readable display title.
pub fn rule_from_input(input: &str) -> Result<UserGameRule, String> {
    let exe = normalize_exe_input(input)
        .ok_or_else(|| "Type an executable name, for example hollow_knight.exe.".to_string())?;
    let name = display_name_from_exe(input);
    if name.is_empty() {
        return Err("Type an executable name, for example hollow_knight.exe.".into());
    }
    Ok(UserGameRule {
        exe,
        name,
        paused: false,
    })
}

/// Add a rule to the list. A duplicate executable updates its display name
/// and unpauses it instead of adding a second row.
pub fn add_rule(rules: &mut Vec<UserGameRule>, input: &str) -> Result<UserGameRule, String> {
    let mut rule = rule_from_input(input)?;
    if let Some(existing) = rules.iter_mut().find(|item| item.exe == rule.exe) {
        existing.name = rule.name.clone();
        existing.paused = false;
        return Ok(existing.clone());
    }
    rule.paused = false;
    rules.push(rule.clone());
    rules.sort_by(|a, b| {
        a.name
            .to_lowercase()
            .cmp(&b.name.to_lowercase())
            .then_with(|| a.exe.cmp(&b.exe))
    });
    Ok(rule)
}

/// Remove one rule by executable name. Returns true when a row was removed.
pub fn remove_rule(rules: &mut Vec<UserGameRule>, exe: &str) -> bool {
    let before = rules.len();
    rules.retain(|rule| !rule.exe.eq_ignore_ascii_case(exe));
    rules.len() != before
}

/// Pause or resume one rule by executable name. Returns true when it changed.
pub fn set_paused(rules: &mut [UserGameRule], exe: &str, paused: bool) -> bool {
    let mut changed = false;
    for rule in rules.iter_mut() {
        if rule.exe.eq_ignore_ascii_case(exe) && rule.paused != paused {
            rule.paused = paused;
            changed = true;
        }
    }
    changed
}

/// The first rule whose executable matches the process name or executable
/// path, paused or not. The built-in detector passes lower-case names, but
/// matching is case-insensitive here as well.
pub fn rule_for_process<'a>(
    rules: &'a [UserGameRule],
    process_name: &str,
    exe_path: &str,
) -> Option<&'a UserGameRule> {
    let process_exe = crate::apprules::exe_name(process_name);
    let path_exe = crate::apprules::exe_name(exe_path);
    rules.iter().find(|rule| {
        !rule.exe.is_empty()
            && (rule.exe.eq_ignore_ascii_case(&process_exe)
                || (!path_exe.is_empty() && rule.exe.eq_ignore_ascii_case(&path_exe)))
    })
}

/// The first active (not paused) rule for a running process.
pub fn active_rule_for_process<'a>(
    rules: &'a [UserGameRule],
    process_name: &str,
    exe_path: &str,
) -> Option<&'a UserGameRule> {
    rule_for_process(rules, process_name, exe_path).filter(|rule| !rule.paused)
}

/// True when an active rule names this executable or path.
pub fn is_user_game(rules: &[UserGameRule], process_name: &str, exe_path: &str) -> bool {
    active_rule_for_process(rules, process_name, exe_path).is_some()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_normalised_and_examples_are_readable() {
        assert_eq!(
            normalize_exe_input("hollow_knight.exe").as_deref(),
            Some("hollow_knight.exe")
        );
        assert_eq!(
            normalize_exe_input("Hollow_Knight").as_deref(),
            Some("hollow_knight.exe")
        );
        assert_eq!(
            normalize_exe_input(r"C:\Games\My Indie Game\MyIndieGame.EXE").as_deref(),
            Some("myindiegame.exe")
        );
        assert_eq!(normalize_exe_input("   "), None);
        assert_eq!(display_name_from_exe("hollow_knight.exe"), "Hollow Knight");
        assert_eq!(display_name_from_exe("MyIndieGame.exe"), "MyIndieGame");
        assert_eq!(display_name_from_exe(r"C:\Games\my-game.exe"), "My Game");
        assert!(rule_from_input("   ").is_err());
    }

    #[test]
    fn rules_can_be_added_paused_resumed_and_removed() {
        let mut rules = Vec::new();
        let rule = add_rule(&mut rules, "hollow_knight.exe").expect("add rule");
        assert_eq!(rule.name, "Hollow Knight");
        assert!(!rule.paused);
        assert_eq!(rules.len(), 1);
        // A duplicate updates the one row instead of adding another.
        add_rule(&mut rules, "Hollow_Knight").expect("duplicate");
        assert_eq!(rules.len(), 1);
        assert!(set_paused(&mut rules, "hollow_knight.exe", true));
        assert!(rules[0].paused);
        assert!(!is_user_game(&rules, "hollow_knight.exe", ""));
        assert!(set_paused(&mut rules, "hollow_knight.exe", false));
        assert!(is_user_game(
            &rules,
            "Hollow_Knight.exe",
            r"D:\Games\Hollow Knight\hollow_knight.exe"
        ));
        assert!(remove_rule(&mut rules, "HOLLOW_KNIGHT.EXE"));
        assert!(rules.is_empty());
        assert!(!remove_rule(&mut rules, "missing.exe"));
    }

    #[test]
    fn a_rule_matches_the_exe_name_not_a_partial_name() {
        let mut rules = Vec::new();
        add_rule(&mut rules, "mygame.exe").expect("add rule");
        assert!(is_user_game(&rules, "mygame.exe", r"C:\Indie\mygame.exe"));
        assert!(!is_user_game(
            &rules,
            "mygame_helper.exe",
            r"C:\Indie\mygame_helper.exe"
        ));
        assert!(!is_user_game(&rules, "other.exe", r"C:\Indie\other.exe"));
    }
}
