//! Встроенные иконки для пакетов, которых нет в theSVG.
//!
//! Файлы лежат в `assets/package-icons/` и компилируются в бинарник, поэтому
//! витрина получает их даже при сборке без сети. Источники и лицензии
//! перечислены в `assets/icons/ATTRIBUTION.txt` при использовании.

/// Одна встроенная иконка: имя пакета, файл, байты и происхождение.
pub struct BuiltinIcon {
    pub package: &'static str,
    pub filename: &'static str,
    pub bytes: &'static [u8],
    pub source: &'static str,
    pub license: &'static str,
}

pub const ICONS: &[BuiltinIcon] = &[
    BuiltinIcon {
        package: "openshot",
        filename: "openshot.svg",
        bytes: include_bytes!("../../assets/package-icons/openshot.svg"),
        source: "https://github.com/OpenShot/openshot-qt/blob/develop/images/openshot.svg",
        license: "GPL-3.0-or-later",
    },
    BuiltinIcon {
        package: "virt-manager",
        filename: "virt-manager.png",
        bytes: include_bytes!("../../assets/package-icons/virt-manager.png"),
        source: "https://github.com/virt-manager/virt-manager/blob/main/data/icons/256x256/apps/virt-manager.png",
        license: "GPL-2.0-or-later",
    },
    BuiltinIcon {
        package: "ghidra",
        filename: "ghidra.png",
        bytes: include_bytes!("../../assets/package-icons/ghidra.png"),
        source: "https://github.com/NationalSecurityAgency/ghidra/blob/master/Ghidra/Framework/Gui/src/main/resources/images/GhidraIcon256.png",
        license: "Apache-2.0",
    },
    BuiltinIcon {
        package: "fluffychat",
        filename: "fluffychat.svg",
        bytes: include_bytes!("../../assets/package-icons/fluffychat.svg"),
        source: "https://github.com/krille-chan/fluffychat/blob/main/assets/logo/vector/logo_standalone.svg",
        license: "AGPL-3.0-or-later",
    },
    BuiltinIcon {
        package: "mages",
        filename: "mages.svg",
        bytes: include_bytes!("../../assets/package-icons/mages.svg"),
        source: "https://github.com/mlm-games/Mages/blob/main/fastlane/metadata/android/en-US/images/icon.svg",
        license: "GPL-3.0-or-later",
    },
    BuiltinIcon {
        package: "strawberry",
        filename: "strawberry.png",
        bytes: include_bytes!("../../assets/package-icons/strawberry.png"),
        source: "https://github.com/strawberrymusicplayer/strawberry/blob/master/data/icons/128x128/strawberry.png",
        license: "GPL-3.0-or-later",
    },
    BuiltinIcon {
        package: "yggstack",
        filename: "yggstack.svg",
        bytes: include_bytes!("../../assets/package-icons/yggstack.svg"),
        source: "https://github.com/yggdrasil-network/yggdrasil-go/blob/develop/contrib/logo/ygg-neilalexander.svg",
        license: "GPL-3.0-or-later",
    },
];

/// Пакеты, чьи имена в репозитории отличаются от имени проекта.
const ALIASES: &[(&str, &str)] = &[
    ("openshot-4.1", "openshot"),
    ("openshot-qt", "openshot"),
    ("fluffychat-tor-bundle", "fluffychat"),
    ("mages-tor-bundle", "mages"),
    ("strawberry-music-player", "strawberry"),
    ("virtmanager", "virt-manager"),
    ("yggdrasil", "yggstack"),
    ("yggstack-android", "yggstack"),
];

/// Найти встроенную иконку по имени пакета.
pub fn find(package: &str) -> Option<&'static BuiltinIcon> {
    let mut key = package.trim().to_ascii_lowercase();
    if let Some((_, target)) = ALIASES.iter().find(|(from, _)| *from == key.as_str()) {
        key = (*target).to_string();
    }
    ICONS.iter().find(|icon| icon.package == key)
}

/// Текст для `assets/icons/ATTRIBUTION.txt` по использованным иконкам.
pub fn attribution(used: &[&BuiltinIcon]) -> String {
    if used.is_empty() {
        return String::new();
    }
    let mut text = String::from("Some package icons are provided by their upstream projects:\n");
    for icon in used {
        text.push_str(&format!(
            "- {}: {} ({})\n",
            icon.package, icon.source, icon.license
        ));
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_known_packages_and_aliases() {
        assert_eq!(find("ghidra").unwrap().filename, "ghidra.png");
        assert_eq!(find("OpenShot").unwrap().filename, "openshot.svg");
        assert_eq!(find("openshot-4.1").unwrap().package, "openshot");
        assert_eq!(find("mages-tor-bundle").unwrap().package, "mages");
        assert!(find("unknown-tool").is_none());
    }

    #[test]
    fn builtin_icons_are_valid_images() {
        for icon in ICONS {
            assert!(!icon.bytes.is_empty(), "{} is empty", icon.package);
            if icon.filename.ends_with(".svg") {
                let text = std::str::from_utf8(icon.bytes).unwrap();
                assert!(text.contains("<svg"), "{} is not SVG", icon.package);
                assert!(
                    !text.to_ascii_lowercase().contains("<script"),
                    "{} contains script",
                    icon.package
                );
            }
        }
    }

    #[test]
    fn attribution_lists_sources() {
        let used = vec![find("ghidra").unwrap()];
        let text = attribution(&used);
        assert!(text.contains("ghidra"));
        assert!(text.contains("Apache-2.0"));
        assert!(attribution(&[]).is_empty());
    }
}
