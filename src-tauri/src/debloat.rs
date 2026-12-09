//! Debloat: removing apps that come with Windows. Only for the current user; apps can come back
//! from the Microsoft Store, but In8 can't undo a removal by itself.

use std::collections::HashSet;

use serde::{Deserialize, Serialize};

use crate::catalog::WingetPackage;
use crate::error::{Error, Result};
use crate::exec::{self, Cmd};
use crate::platform::{Os, PlatformInfo};
use crate::pm::{InstallAction, winget};

const EMBEDDED_DEBLOAT: &str = include_str!("../../catalog/debloat.json");

/// Removes every package named in `IN8_APPX` (`;`-separated). The names travel in an environment
/// variable, so the script itself is constant and nothing from data becomes PowerShell code.
const REMOVE_APPX_SCRIPT: &str = "$ErrorActionPreference = 'Stop'; $ProgressPreference = 'SilentlyContinue'; \
foreach ($name in $env:IN8_APPX.Split(';')) { \
foreach ($package in @(Get-AppxPackage -Name $name)) { \
Write-Output \"Removing $($package.PackageFullName)\"; Remove-AppxPackage -Package $package.PackageFullName } }";

/// Removes the installed Windows capabilities whose names start with a name in `IN8_CAPABILITY`
/// (`;`-separated; versions differ between Windows builds). Needs administrator rights.
const REMOVE_CAPABILITY_SCRIPT: &str = "$ErrorActionPreference = 'Stop'; $ProgressPreference = 'SilentlyContinue'; \
foreach ($name in $env:IN8_CAPABILITY.Split(';')) { \
foreach ($capability in @(Get-WindowsCapability -Online -Name \"$name~*\" | Where-Object State -eq 'Installed')) { \
Write-Output \"Removing $($capability.Name)\"; $result = Remove-WindowsCapability -Online -Name $capability.Name; \
if ($result.RestartNeeded) { Write-Output 'Restart Windows to finish the removal.' } } }";

const LIST_APPX_SCRIPT: &str =
    "$ProgressPreference = 'SilentlyContinue'; Get-AppxPackage | ForEach-Object { $_.Name }";

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DebloatCatalog {
    pub version: u32,
    pub items: Vec<DebloatItem>,
}

/// Mirrored in `src/lib/types.ts` (`DebloatItem`).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DebloatItem {
    pub id: String,
    pub name: String,
    pub description: String,
    pub level: Level,
    /// Appx package names (`Get-AppxPackage -Name`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub appx: Vec<String>,
    /// A winget package to uninstall (for apps that aren't Appx, like OneDrive).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub winget: Option<String>,
    /// A Windows capability (optional feature), without the `~~~~version` part. Needs administrator rights.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub capability: Option<String>,
    /// The servicing package that is installed while the capability is (read without administrator rights).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cbs: Option<String>,
    /// The app's key under the Windows `Uninstall` registry key, for apps winget only knows from there
    /// (like the Copilot app). Removed with `winget uninstall --product-code`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub arp: Option<String>,
}

impl DebloatItem {
    pub fn requires_admin(&self) -> bool {
        self.capability.is_some()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Level {
    /// Nothing depends on it.
    Safe,
    /// Can break something someone uses; the UI asks before running.
    Advanced,
}

/// Mirrored in `src/lib/types.ts` (`DebloatInfo`).
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DebloatInfo {
    #[serde(flatten)]
    pub item: DebloatItem,
    pub installed: bool,
    pub requires_admin: bool,
}

fn is_appx_name(name: &str) -> bool {
    !name.is_empty()
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-' || c == '_')
}

/// Uninstall keys are product names ("Microsoft Copilot") or GUIDs ("{…}").
fn is_arp_key(key: &str) -> bool {
    !key.trim().is_empty()
        && key
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || " .-_{}".contains(c))
}

impl DebloatCatalog {
    pub fn load_embedded() -> Result<Self> {
        Self::parse(EMBEDDED_DEBLOAT)
    }

    pub fn parse(json: &str) -> Result<Self> {
        let catalog: DebloatCatalog =
            serde_json::from_str(json).map_err(|e| Error::Catalog(format!("debloat: {e}")))?;
        let mut seen = HashSet::new();
        for item in &catalog.items {
            let invalid =
                |reason: &str| Error::Catalog(format!("debloat \"{}\": {reason}", item.id));
            if item.id.is_empty()
                || !item
                    .id
                    .chars()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
            {
                return Err(invalid("bad id"));
            }
            if !seen.insert(item.id.as_str()) {
                return Err(invalid("duplicate id"));
            }
            let kinds = usize::from(!item.appx.is_empty())
                + usize::from(item.winget.is_some())
                + usize::from(item.capability.is_some())
                + usize::from(item.arp.is_some());
            if kinds != 1 {
                return Err(invalid(
                    "needs exactly one of appx, winget, capability or arp",
                ));
            }
            if item.arp.as_deref().is_some_and(|key| !is_arp_key(key)) {
                return Err(invalid(
                    "arp keys use letters, digits, spaces, dots, dashes, underscores and braces",
                ));
            }
            if item.capability.is_some() != item.cbs.is_some() {
                return Err(invalid("a capability needs its cbs package, and only it"));
            }
            if ![&item.capability, &item.cbs]
                .into_iter()
                .flatten()
                .all(|name| is_appx_name(name))
            {
                return Err(invalid(
                    "capability and cbs names use letters, digits, dots, dashes and underscores",
                ));
            }
            if !item.appx.iter().all(|name| is_appx_name(name)) {
                return Err(invalid(
                    "appx names use letters, digits, dots, dashes and underscores",
                ));
            }
        }
        Ok(catalog)
    }

    pub fn get(&self, id: &str) -> Option<&DebloatItem> {
        self.items.iter().find(|item| item.id == id)
    }
}

/// Every item with whether it's installed for this user. Empty outside Windows.
pub fn list(catalog: &DebloatCatalog, platform: &PlatformInfo) -> Result<Vec<DebloatInfo>> {
    if platform.os != Os::Windows {
        return Ok(Vec::new());
    }
    let appx: HashSet<String> = exec::capture(&powershell(LIST_APPX_SCRIPT))
        .map(|output| output.lines().map(|l| l.trim().to_lowercase()).collect())
        .unwrap_or_default();
    let winget_packages: Vec<WingetPackage> = catalog
        .items
        .iter()
        .filter_map(|item| item.winget.clone().map(WingetPackage::Id))
        .collect();
    let winget_installed: HashSet<String> = if winget_packages.is_empty() {
        HashSet::new()
    } else {
        winget::installed_among(&winget_packages.iter().collect::<Vec<_>>())?
            .into_iter()
            .map(|id| id.to_lowercase())
            .collect()
    };
    let cbs = if catalog.items.iter().any(|item| item.cbs.is_some()) {
        installed_cbs_packages()
    } else {
        HashSet::new()
    };
    let arp = if catalog.items.iter().any(|item| item.arp.is_some()) {
        uninstall_keys()
    } else {
        Vec::new()
    };
    Ok(catalog
        .items
        .iter()
        .map(|item| {
            let found = item
                .arp
                .as_deref()
                .and_then(|key| arp.iter().find(|entry| entry.key.eq_ignore_ascii_case(key)));
            DebloatInfo {
                // Uninstalling something installed for every user needs administrator rights.
                requires_admin: item.requires_admin() || found.is_some_and(|entry| entry.machine),
                installed: found.is_some()
                    || item
                        .cbs
                        .as_ref()
                        .is_some_and(|name| cbs.contains(&name.to_lowercase()))
                    || item
                        .appx
                        .iter()
                        .any(|name| appx.contains(&name.to_lowercase()))
                    || item
                        .winget
                        .as_ref()
                        .is_some_and(|id| winget_installed.contains(&id.to_lowercase())),
                item: item.clone(),
            }
        })
        .collect())
}

/// Names (lowercase, without `~version`) of the servicing packages installed now. Windows keeps
/// superseded versions around in other states, so only `CurrentState` 112 (installed) counts.
#[cfg(windows)]
fn installed_cbs_packages() -> HashSet<String> {
    use winreg::RegKey;
    use winreg::enums::{HKEY_LOCAL_MACHINE, KEY_READ};
    const PACKAGES: &str =
        r"SOFTWARE\Microsoft\Windows\CurrentVersion\Component Based Servicing\Packages";
    const INSTALLED: u32 = 112;
    let Ok(packages) =
        RegKey::predef(HKEY_LOCAL_MACHINE).open_subkey_with_flags(PACKAGES, KEY_READ)
    else {
        return HashSet::new();
    };
    packages
        .enum_keys()
        .flatten()
        .filter(|key| {
            packages
                .open_subkey_with_flags(key, KEY_READ)
                .and_then(|package| package.get_value::<u32, _>("CurrentState"))
                .is_ok_and(|state| state == INSTALLED)
        })
        .filter_map(|key| key.split('~').next().map(str::to_lowercase))
        .collect()
}

#[cfg(not(windows))]
fn installed_cbs_packages() -> HashSet<String> {
    HashSet::new()
}

/// A key under one of the `Uninstall` registry keys.
struct UninstallEntry {
    key: String,
    /// Installed for every user (under HKLM).
    machine: bool,
}

/// Apps in Windows' "Installed apps" list, from the 64-bit, 32-bit and per-user `Uninstall` keys.
#[cfg(windows)]
fn uninstall_keys() -> Vec<UninstallEntry> {
    use winreg::RegKey;
    use winreg::enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ};
    const UNINSTALL: &str = r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall";
    const UNINSTALL_32: &str = r"SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall";
    [
        (HKEY_LOCAL_MACHINE, UNINSTALL, true),
        (HKEY_LOCAL_MACHINE, UNINSTALL_32, true),
        (HKEY_CURRENT_USER, UNINSTALL, false),
    ]
    .into_iter()
    .filter_map(|(hive, path, machine)| {
        let keys = RegKey::predef(hive)
            .open_subkey_with_flags(path, KEY_READ)
            .ok()?;
        Some(
            keys.enum_keys()
                .flatten()
                .map(|key| UninstallEntry { key, machine })
                .collect::<Vec<_>>(),
        )
    })
    .flatten()
    .collect()
}

#[cfg(not(windows))]
fn uninstall_keys() -> Vec<UninstallEntry> {
    Vec::new()
}

fn powershell(script: &str) -> Cmd {
    Cmd::new("powershell.exe").args(["-NoProfile", "-NonInteractive", "-Command", script])
}

/// What removes an item: its command, checked afterwards when the item is found by its Uninstall key.
pub fn remove_action(item: &DebloatItem) -> InstallAction {
    let cmd = remove_cmd(item);
    match &item.arp {
        Some(key) => InstallAction::UninstallArp {
            cmd,
            key: key.clone(),
        },
        None => InstallAction::Command(cmd),
    }
}

/// Whether an app is still listed under an Uninstall key.
pub fn arp_installed(key: &str) -> bool {
    uninstall_keys()
        .iter()
        .any(|entry| entry.key.eq_ignore_ascii_case(key))
}

/// The command that removes an item for the current user.
pub fn remove_cmd(item: &DebloatItem) -> Cmd {
    if let Some(capability) = &item.capability {
        return powershell(REMOVE_CAPABILITY_SCRIPT).env("IN8_CAPABILITY", capability.as_str());
    }
    if let Some(key) = &item.arp {
        return Cmd::new("winget").args([
            "uninstall",
            "--product-code",
            key.as_str(),
            "--exact",
            "--silent",
            "--accept-source-agreements",
            "--disable-interactivity",
        ]);
    }
    match &item.winget {
        Some(id) => Cmd::new("winget").args([
            "uninstall",
            "--id",
            id.as_str(),
            "--exact",
            "--silent",
            "--accept-source-agreements",
            "--disable-interactivity",
        ]),
        None => powershell(REMOVE_APPX_SCRIPT).env("IN8_APPX", item.appx.join(";")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embedded_debloat_is_valid() {
        let catalog =
            DebloatCatalog::load_embedded().expect("embedded debloat list should be valid");
        assert_eq!(catalog.get("xbox").unwrap().level, Level::Advanced);
        assert_eq!(catalog.get("clipchamp").unwrap().level, Level::Safe);
    }

    #[test]
    fn appx_names_go_through_the_environment() {
        let catalog = DebloatCatalog::load_embedded().unwrap();
        let cmd = remove_cmd(catalog.get("outlook-mail").unwrap());
        assert_eq!(
            cmd.args.last().map(String::as_str),
            Some(REMOVE_APPX_SCRIPT)
        );
        assert_eq!(
            cmd.env,
            [(
                "IN8_APPX".to_string(),
                "Microsoft.OutlookForWindows;microsoft.windowscommunicationsapps".to_string()
            )]
        );
        let onedrive = remove_cmd(catalog.get("onedrive").unwrap());
        assert_eq!(onedrive.program, "winget");
        let recorder = remove_cmd(catalog.get("steps-recorder").unwrap());
        assert_eq!(
            recorder.args.last().map(String::as_str),
            Some(REMOVE_CAPABILITY_SCRIPT)
        );
        assert_eq!(
            recorder.env,
            [(
                "IN8_CAPABILITY".to_string(),
                "App.StepsRecorder".to_string()
            )]
        );
        assert!(catalog.get("steps-recorder").unwrap().requires_admin());
        assert!(matches!(
            remove_action(catalog.get("copilot").unwrap()),
            InstallAction::UninstallArp { key, .. } if key == "Microsoft Copilot"
        ));
        assert!(matches!(
            remove_action(catalog.get("clipchamp").unwrap()),
            InstallAction::Command(_)
        ));
        let copilot = remove_cmd(catalog.get("copilot").unwrap());
        assert_eq!(copilot.program, "winget");
        assert!(
            copilot
                .args
                .windows(2)
                .any(|pair| pair == ["--product-code", "Microsoft Copilot"])
        );
    }

    /// Reads this machine (nothing changes): which debloat items are installed and which tweaks are applied.
    /// Run with `cargo test real_system_state -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn real_system_state() {
        let platform = PlatformInfo::detect();
        for info in list(&DebloatCatalog::load_embedded().unwrap(), &platform).unwrap() {
            println!("debloat {:<14} installed={}", info.item.id, info.installed);
        }
        let state = crate::tweaks::TweakState::new(&std::env::temp_dir().join("in8-real-state"));
        let catalog = crate::tweaks::TweakCatalog::load_embedded().unwrap();
        for info in crate::tweaks::list(&catalog, &platform, &state) {
            println!("tweak {:<26} applied={}", info.tweak.id, info.applied);
        }
    }

    #[test]
    fn rejects_unsafe_appx_names() {
        let json = r#"{ "version": 1, "items": [ { "id": "x", "name": "X", "description": "",
            "level": "safe", "appx": ["Microsoft.*"] } ] }"#;
        assert!(DebloatCatalog::parse(json).is_err());
        let both = r#"{ "version": 1, "items": [ { "id": "x", "name": "X", "description": "",
            "level": "safe" } ] }"#;
        assert!(DebloatCatalog::parse(both).is_err());
        let no_cbs = r#"{ "version": 1, "items": [ { "id": "x", "name": "X", "description": "",
            "level": "safe", "capability": "App.StepsRecorder" } ] }"#;
        assert!(DebloatCatalog::parse(no_cbs).is_err());
        let bad_arp = r#"{ "version": 1, "items": [ { "id": "x", "name": "X", "description": "",
            "level": "safe", "arp": "a\\b" } ] }"#;
        assert!(DebloatCatalog::parse(bad_arp).is_err());
    }
}
