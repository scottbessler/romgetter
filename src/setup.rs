//! Which emulator setup the ROMs folder belongs to, RetroDECK or EmuDeck, and where its
//! emulators look for texture packs. Run at startup: it fills in the `[textures]` folders
//! in config.toml (and the ROMs folder, when the configured one isn't there but EmuDeck's is).
//!
//! RetroDECK keeps every emulator's textures under `<retrodeck>/texture_packs`. EmuDeck
//! leaves them where each emulator puts them:
//! - Dolphin: its user folder's `Load/Textures` (the flatpak's data folder on Linux,
//!   `%APPDATA%\EmuDeck\Emulators\Dolphin-x64\User` on Windows),
//! - Mupen64Plus-Next: `Mupen64plus/hires_texture` and `/cache` in RetroArch's system folder,
//!   which EmuDeck points at `Emulation/bios`.
//!
//! Packs that are off wait in a folder next to each of those (`romgetter-off`), so turning
//! one on or off is a rename on one drive, never a copy. (Not a hidden folder inside
//! Dolphin's: Dolphin searches all of `Load/Textures` for `<disc ID>.txt` files and loads
//! the folder holding one, so a pack there would still load.)

use crate::config::{Config, TextureDirs};
use std::path::{Path, PathBuf};

pub const RETRODECK: &str = "RetroDECK";
pub const EMUDECK: &str = "EmuDeck";

/// Where to look: the home folder, the per-user config folder (`~/.config`, or `%APPDATA%`
/// on Windows) and whether this is Windows.
pub struct Env {
    pub home: PathBuf,
    pub config: PathBuf,
    pub windows: bool,
}

impl Env {
    pub fn current() -> Option<Self> {
        let b = directories::BaseDirs::new()?;
        Some(Self { home: b.home_dir().to_path_buf(), config: b.config_dir().to_path_buf(), windows: cfg!(windows) })
    }

    /// EmuDeck's settings file.
    fn emudeck_settings(&self) -> Option<PathBuf> {
        let candidates = if self.windows {
            vec![sub(&self.config, "EmuDeck/settings.ps1")]
        } else {
            vec![sub(&self.home, "emudeck/settings.sh"), sub(&self.config, "EmuDeck/settings.sh")]
        };
        candidates.into_iter().find(|p| p.is_file())
    }

    fn expand(&self, s: &str) -> PathBuf {
        match s.strip_prefix('~') {
            Some(rest) => self.home.join(rest.trim_start_matches(['/', '\\'])),
            None => PathBuf::from(s.replace("$HOME", &self.home.to_string_lossy())),
        }
    }
}

/// `base` joined with `rel` ("a/b/c") a part at a time, so the separators are all the
/// system's (no `C:\\Users\\x\\AppData/EmuDeck/Emulators` on Windows).
pub fn sub(base: &Path, rel: &str) -> PathBuf {
    rel.split('/').fold(base.to_path_buf(), |p, part| p.join(part))
}

pub struct Detected {
    pub setup: &'static str,
    /// EmuDeck's ROMs folder, when the configured one isn't there and this one is.
    pub roms_dir: Option<PathBuf>,
    pub textures: TextureDirs,
}

/// `name=value` from a settings.sh / settings.ps1 (`$romsPath="C:\Emulation\roms"`).
fn setting(text: &str, name: &str) -> Option<String> {
    text.lines().rev().find_map(|l| {
        let (k, v) = l.trim().split_once('=')?;
        (k.trim().trim_start_matches('$') == name).then(|| v.trim().trim_matches(['"', '\'']).to_string()).filter(|v| !v.is_empty())
    })
}

/// RetroArch's `system_directory`, if set to a real folder (not "default").
fn retroarch_system_dir(cfg: &Path, env: &Env) -> Option<PathBuf> {
    let text = std::fs::read_to_string(cfg).ok()?;
    let v = setting(&text, "system_directory")?;
    (v != "default" && !v.starts_with(':')).then(|| env.expand(&v))
}

/// RetroDECK's folders: everything under `texture_packs` next to the roms folder.
pub fn retrodeck(roms_dir: &Path, home: Option<&Path>) -> TextureDirs {
    let root = roms_dir.parent().unwrap_or(roms_dir).join("texture_packs");
    TextureDirs {
        setup: Some(RETRODECK.into()),
        dolphin: Some(sub(&root, "Dolphin/Textures")),
        n64: Some(sub(&root, "retroarch-core/Mupen64Plus/hires_texture")),
        n64_cache: Some(sub(&root, "retroarch-core/Mupen64Plus/cache")),
        dolphin_off: Some(root.join("romgetter")),
        n64_off: Some(root.join("romgetter")),
        retroarch_options: home.map(|h| sub(h, ".var/app/net.retrodeck.retrodeck/config/retroarch/retroarch-core-options.cfg")),
    }
}

/// EmuDeck's folders, for an `Emulation` folder (the one holding roms/, bios/, tools/).
fn emudeck(emulation: &Path, env: &Env) -> TextureDirs {
    let (dolphin, retroarch) = if env.windows {
        let emus = sub(&env.config, "EmuDeck/Emulators");
        (sub(&emus, "Dolphin-x64/User/Load/Textures"), emus.join("RetroArch"))
    } else {
        let flatpak = sub(&env.home, ".var/app");
        (
            sub(&flatpak, "org.DolphinEmu.dolphin-emu/data/dolphin-emu/Load/Textures"),
            sub(&flatpak, "org.libretro.RetroArch/config/retroarch"),
        )
    };
    let system = retroarch_system_dir(&retroarch.join("retroarch.cfg"), env).unwrap_or_else(|| emulation.join("bios"));
    let mupen = system.join("Mupen64plus");
    TextureDirs {
        setup: Some(EMUDECK.into()),
        // off packs wait next to the live folders, so they're on the same drive
        dolphin_off: dolphin.parent().map(|p| p.join("romgetter-off")),
        dolphin: Some(dolphin),
        n64: Some(mupen.join("hires_texture")),
        n64_cache: Some(mupen.join("cache")),
        n64_off: Some(mupen.join("romgetter-off")),
        retroarch_options: Some(retroarch.join("retroarch-core-options.cfg")),
    }
}

/// Which setup `roms_dir` belongs to. EmuDeck when its settings name this ROMs folder (or
/// the configured one is missing and EmuDeck's exists), or when the folder above it has
/// EmuDeck's `tools/launchers`; RetroDECK otherwise.
pub fn detect(roms_dir: &Path, env: &Env) -> Detected {
    let emudeck_roms =
        env.emudeck_settings().and_then(|p| std::fs::read_to_string(p).ok()).and_then(|t| setting(&t, "romsPath")).map(|v| env.expand(&v));
    let same = |a: &Path, b: &Path| a == b || a.canonicalize().is_ok_and(|a| b.canonicalize().ok() == Some(a));
    let switch = emudeck_roms.as_ref().filter(|r| !roms_dir.is_dir() && r.is_dir()).cloned();
    let roms = switch.as_deref().unwrap_or(roms_dir);
    let emulation = roms.parent().unwrap_or(roms).to_path_buf();
    let is_emudeck =
        switch.is_some() || emudeck_roms.as_deref().is_some_and(|r| same(r, roms_dir)) || sub(&emulation, "tools/launchers").is_dir();
    if is_emudeck {
        Detected { setup: EMUDECK, textures: emudeck(&emulation, env), roms_dir: switch }
    } else {
        Detected { setup: RETRODECK, roms_dir: None, textures: retrodeck(roms_dir, Some(&env.home)) }
    }
}

/// Bring the config in line with the setup found: a missing ROMs folder becomes EmuDeck's,
/// and the texture folders are filled in. Folders set by hand stay as long as the setup
/// is the same one; when it changes, they all follow the new one. Returns what changed.
pub fn apply(cfg: &mut Config, env: &Env) -> Vec<String> {
    let found = detect(&cfg.roms_dir, env);
    let mut changes = Vec::new();
    if let Some(r) = found.roms_dir {
        changes.push(format!("ROMs folder → {} ({EMUDECK})", r.display()));
        cfg.roms_dir = r;
    }
    let t = &mut cfg.textures;
    let new_setup = t.setup.as_deref() != Some(found.setup);
    if new_setup {
        changes.push(format!("texture folders → {}'s", found.setup));
    }
    for (have, want) in [
        (&mut t.dolphin, found.textures.dolphin),
        (&mut t.n64, found.textures.n64),
        (&mut t.n64_cache, found.textures.n64_cache),
        (&mut t.dolphin_off, found.textures.dolphin_off),
        (&mut t.n64_off, found.textures.n64_off),
        (&mut t.retroarch_options, found.textures.retroarch_options),
    ] {
        if (new_setup || have.is_none()) && *have != want {
            if !new_setup && let Some(w) = &want {
                changes.push(format!("texture folder → {}", w.display()));
            }
            *have = want;
        }
    }
    t.setup = Some(found.setup.into());
    changes
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("romgetter-setup-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn reads_settings_lines() {
        assert_eq!(setting("$romsPath=\"C:\\Emulation\\roms\"\r\n", "romsPath").as_deref(), Some("C:\\Emulation\\roms"));
        assert_eq!(setting("emulationPath=~/Emulation\nromsPath=~/Emulation/roms\n", "romsPath").as_deref(), Some("~/Emulation/roms"));
        assert_eq!(setting("system_directory = \"default\"\n", "system_directory").as_deref(), Some("default"));
        assert_eq!(setting("romsPathX=1\n", "romsPath"), None);
    }

    #[test]
    fn retrodeck_by_default() {
        let home = tmp("rd");
        let env = Env { home: home.clone(), config: home.join(".config"), windows: false };
        let roms = home.join("retrodeck/roms");
        std::fs::create_dir_all(&roms).unwrap();
        let d = detect(&roms, &env);
        assert_eq!(d.setup, RETRODECK);
        assert_eq!(d.textures.dolphin, Some(home.join("retrodeck/texture_packs/Dolphin/Textures")));
        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn emudeck_on_linux_switches_a_missing_roms_folder() {
        let home = tmp("edl");
        let env = Env { home: home.clone(), config: home.join(".config"), windows: false };
        std::fs::create_dir_all(home.join("emudeck")).unwrap();
        std::fs::write(home.join("emudeck/settings.sh"), "emulationPath=~/Emulation\nromsPath=~/Emulation/roms\n").unwrap();
        std::fs::create_dir_all(home.join("Emulation/roms/gc")).unwrap();
        let mut cfg = Config { roms_dir: home.join("retrodeck/roms"), ..Config::default() };
        let changes = apply(&mut cfg, &env);
        assert_eq!(cfg.roms_dir, home.join("Emulation/roms"));
        assert_eq!(changes.len(), 2, "{changes:?}");
        let t = &cfg.textures;
        assert_eq!(t.setup.as_deref(), Some(EMUDECK));
        assert_eq!(t.dolphin, Some(home.join(".var/app/org.DolphinEmu.dolphin-emu/data/dolphin-emu/Load/Textures")));
        assert_eq!(t.n64, Some(home.join("Emulation/bios/Mupen64plus/hires_texture")));
        assert_eq!(t.n64_off, Some(home.join("Emulation/bios/Mupen64plus/romgetter-off")));
        assert_eq!(t.dolphin_off, Some(home.join(".var/app/org.DolphinEmu.dolphin-emu/data/dolphin-emu/Load/romgetter-off")));
        assert_eq!(t.retroarch_options, Some(home.join(".var/app/org.libretro.RetroArch/config/retroarch/retroarch-core-options.cfg")));
        // run again: nothing to do; a folder set by hand stays
        cfg.textures.dolphin = Some(home.join("mine"));
        assert_eq!(apply(&mut cfg, &env), Vec::<String>::new());
        assert_eq!(cfg.textures.dolphin, Some(home.join("mine")));
        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn emudeck_on_windows_reads_retroarchs_system_folder() {
        let home = tmp("edw");
        let appdata = home.join("AppData/Roaming");
        let env = Env { home: home.clone(), config: appdata.clone(), windows: true };
        let emulation = home.join("Emulation");
        std::fs::create_dir_all(emulation.join("roms")).unwrap();
        std::fs::create_dir_all(appdata.join("EmuDeck/Emulators/RetroArch")).unwrap();
        std::fs::write(appdata.join("EmuDeck/settings.ps1"), format!("$romsPath=\"{}\"\n", emulation.join("roms").display())).unwrap();
        let bios = emulation.join("bios");
        std::fs::write(appdata.join("EmuDeck/Emulators/RetroArch/retroarch.cfg"), format!("system_directory = \"{}\"\n", bios.display()))
            .unwrap();
        // the config said RetroDECK before: everything follows EmuDeck now
        let mut cfg = Config { roms_dir: emulation.join("roms"), ..Config::default() };
        cfg.textures = retrodeck(&cfg.roms_dir, Some(&home));
        let changes = apply(&mut cfg, &env);
        assert_eq!(changes, ["texture folders → EmuDeck's"]);
        assert_eq!(cfg.textures.dolphin, Some(appdata.join("EmuDeck/Emulators/Dolphin-x64/User/Load/Textures")));
        assert_eq!(cfg.textures.n64_cache, Some(bios.join("Mupen64plus/cache")));
        let _ = std::fs::remove_dir_all(&home);
    }
}
