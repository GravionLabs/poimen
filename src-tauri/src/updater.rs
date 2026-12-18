//! Self-update from the latest GitHub release (`tauri-plugin-updater`, [docs/updater.md]).
//! It only runs when the user asks: `update_check` is the one network call poimen makes for it,
//! `update_install` downloads, verifies the signature, installs and restarts.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use poimen_client::protocol::{CHANNEL, Channel};
use serde::Serialize;
use tauri::AppHandle;
use tauri::ipc::Channel as IpcChannel;
use tauri_plugin_updater::{Update, UpdaterExt};

/// Where a build gets its updates, fixed at build time by `POIMEN_UPDATES`: `on` (unset too) is the
/// release page of the stable channel, `off` turns the self-update off without touching the
/// channel (a portable or packaged build that something else updates). A later variant can name
/// another update channel (own endpoint and key) without changing `POIMEN_CHANNEL`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UpdateSource {
    On,
    Off,
}

impl UpdateSource {
    /// The source of a `POIMEN_UPDATES` value: unset, empty or `on` is `On`, `off` is `Off`, else `None`.
    pub const fn parse(value: Option<&str>) -> Option<UpdateSource> {
        match value {
            None => Some(UpdateSource::On),
            Some(v) if v.is_empty() || str_eq(v, "on") => Some(UpdateSource::On),
            Some(v) if str_eq(v, "off") => Some(UpdateSource::Off),
            Some(_) => None,
        }
    }

    /// Whether this source lets the app update itself.
    pub const fn is_on(self) -> bool {
        matches!(self, UpdateSource::On)
    }
}

const fn str_eq(a: &str, b: &str) -> bool {
    let (a, b) = (a.as_bytes(), b.as_bytes());
    if a.len() != b.len() {
        return false;
    }
    let mut i = 0;
    while i < a.len() {
        if a[i] != b[i] {
            return false;
        }
        i += 1;
    }
    true
}

/// The update source of this build (`POIMEN_UPDATES` at build time). An unknown value fails the build.
pub const UPDATES: UpdateSource = match UpdateSource::parse(option_env!("POIMEN_UPDATES")) {
    Some(source) => source,
    None => panic!("POIMEN_UPDATES must be `on` or `off`"),
};

/// Whether a build of `channel` with `source` updates itself: stable and `On` only. An rc build has
/// no updater artifacts and no endpoint (`tauri.rc.conf.json`), the plugin is not registered, and
/// the release test checks updates on the stable app; with `Off` no build registers it.
pub fn enabled(channel: Channel, source: UpdateSource) -> bool {
    channel == Channel::Stable && source.is_on()
}

/// Whether this build updates itself (its channel and `POIMEN_UPDATES`).
pub fn enabled_here() -> bool {
    enabled(CHANNEL, UPDATES)
}

const DISABLED: &str = "This build does not update itself; install the next version by hand";

/// A newer release than the running app (wire shape of `core/updater.ts`).
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct UpdateInfo {
    pub version: String,
    pub current_version: String,
    pub notes: Option<String>,
    pub date: Option<String>,
}

/// Where updates are looked up: the updater plugin, or a fake in the tests.
trait ReleasePage {
    type Release: Release;
    /// The newer release the page offers now; `None` when poimen is up to date.
    async fn latest(&self) -> Result<Option<Self::Release>, String>;
}

/// A newer release that can be installed.
trait Release {
    fn info(&self) -> UpdateInfo;
    async fn install(self) -> Result<(), String>;
}

impl ReleasePage for AppHandle {
    type Release = Update;

    async fn latest(&self) -> Result<Option<Update>, String> {
        self.updater()
            .map_err(|e| e.to_string())?
            .check()
            .await
            .map_err(|e| e.to_string())
    }
}

impl Release for Update {
    fn info(&self) -> UpdateInfo {
        UpdateInfo {
            version: self.version.clone(),
            current_version: self.current_version.clone(),
            notes: self.body.clone(),
            date: self.date.map(|d| d.to_string()),
        }
    }

    async fn install(self) -> Result<(), String> {
        self.download_and_install(|_, _| {}, || {})
            .await
            .map_err(|e| e.to_string())
    }
}

/// Checks again and installs what the page offers now, never the result of an earlier check: its
/// download URL may be gone or point at another release. `found` hears of that release (or of
/// none) before the download starts. Returns the installed release, `None` when there was none.
async fn install_latest<P: ReleasePage>(
    page: &P,
    found: impl FnOnce(Option<UpdateInfo>),
) -> Result<Option<UpdateInfo>, String> {
    let release = page.latest().await?;
    let info = release.as_ref().map(Release::info);
    found(info.clone());
    if let Some(release) = release {
        release.install().await?;
    }
    Ok(info)
}

/// Asks the release page whether a newer version exists; `None` when poimen is up to date.
#[tauri::command]
pub async fn update_check(app: AppHandle) -> Result<Option<UpdateInfo>, String> {
    if !enabled_here() {
        return Err(DISABLED.into());
    }
    Ok(app.latest().await?.as_ref().map(Release::info))
}

/// Downloads and installs the newest update, then restarts. The check is repeated first. The
/// result is the installed release, `None` when up to date (nothing is installed). `found` only
/// shows the version during the download: Tauri does not order it against the result.
#[tauri::command]
pub async fn update_install(
    app: AppHandle,
    found: IpcChannel<Option<UpdateInfo>>,
) -> Result<Option<UpdateInfo>, String> {
    if !enabled_here() {
        return Err(DISABLED.into());
    }
    let installed = install_latest(&app, |info| {
        // A view that is gone does not stop the install.
        let _ = found.send(info);
    })
    .await?;
    if installed.is_some() {
        relaunch(&app)?;
    }
    Ok(installed)
}

/// How to start the new version once this process has ended: a program and its arguments.
#[derive(Debug, PartialEq)]
pub struct Relaunch {
    pub program: PathBuf,
    pub args: Vec<OsString>,
}

/// The `.app` bundle that holds `exe` (`<name>.app/Contents/MacOS/<binary>`), if it is in one.
fn bundle_of(exe: &Path) -> Option<&Path> {
    let macos = exe.parent()?;
    let contents = macos.parent()?;
    let bundle = contents.parent()?;
    let in_bundle = macos.file_name()? == "MacOS"
        && contents.file_name()? == "Contents"
        && bundle.extension()? == "app";
    in_bundle.then_some(bundle)
}

/// The helper that relaunches the app on macOS: it waits until `pid` has ended, then runs
/// `open <bundle>` without `-n`, so LaunchServices reuses the Dock tile of the running app and two
/// instances never run at once. Paths are arguments of the script, never part of its text.
/// `None` when `exe` is not inside a bundle (the caller falls back to `app.restart()`).
pub fn relaunch_command(exe: &Path, pid: u32) -> Option<Relaunch> {
    let bundle = bundle_of(exe)?;
    Some(Relaunch {
        program: "/bin/sh".into(),
        args: vec![
            "-c".into(),
            r#"while kill -0 "$1" 2>/dev/null; do sleep 0.2; done; exec /usr/bin/open "$2""#.into(),
            "poimen-relaunch".into(),
            pid.to_string().into(),
            bundle.as_os_str().to_owned(),
        ],
    })
}

/// Starts the new version. On macOS a detached helper opens the bundle after this process has
/// ended (Tauri's own restart uses `open -n` while the old instance still runs, which gives a
/// second Dock icon); everywhere else, and outside a bundle, it is `app.restart()`. If the helper
/// cannot be started the app stays open and the error says what to do.
fn relaunch(app: &AppHandle) -> Result<(), String> {
    if cfg!(target_os = "macos")
        && let Ok(exe) = std::env::current_exe()
        && let Some(plan) = relaunch_command(&exe, std::process::id())
    {
        spawn_detached(&plan).map_err(|e| {
            format!("The update is installed, but poimen could not restart itself ({e}). Restart poimen by hand.")
        })?;
        app.exit(0);
        return Ok(());
    }
    app.restart()
}

/// Runs `plan` in its own process group without the stdio of this process.
fn spawn_detached(plan: &Relaunch) -> std::io::Result<()> {
    use std::process::Stdio;
    let mut command = poimen_core::gui_path::command(&plan.program);
    command
        .args(&plan.args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        command.process_group(0);
    }
    command.spawn().map(drop)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::{Cell, RefCell};
    use std::collections::VecDeque;
    use std::rc::Rc;

    #[test]
    fn only_a_stable_build_with_updates_on_updates_itself() {
        assert!(enabled(Channel::Stable, UpdateSource::On));
        assert!(!enabled(Channel::Stable, UpdateSource::Off));
        assert!(!enabled(Channel::Rc, UpdateSource::On));
        assert!(!enabled(Channel::Rc, UpdateSource::Off));
    }

    #[test]
    fn the_update_source_parses_on_off_and_unset() {
        assert_eq!(UpdateSource::parse(None), Some(UpdateSource::On));
        assert_eq!(UpdateSource::parse(Some("")), Some(UpdateSource::On));
        assert_eq!(UpdateSource::parse(Some("on")), Some(UpdateSource::On));
        assert_eq!(UpdateSource::parse(Some("off")), Some(UpdateSource::Off));
    }

    #[test]
    fn an_unknown_update_source_is_refused() {
        for value in ["ON", "Off", "false", "0", "no", " off"] {
            assert_eq!(UpdateSource::parse(Some(value)), None, "{value}");
        }
    }

    #[test]
    fn the_relaunch_opens_the_bundle_without_a_new_instance() {
        let exe = Path::new("/Applications/poimen.app/Contents/MacOS/poimen");
        let plan = relaunch_command(exe, 4242).unwrap();
        assert_eq!(plan.program, Path::new("/bin/sh"));
        assert!(!plan.args[1].to_string_lossy().contains("-n"));
        assert_eq!(plan.args[3], OsString::from("4242"));
        assert_eq!(plan.args[4], OsString::from("/Applications/poimen.app"));
    }

    #[test]
    fn a_bundle_path_with_spaces_stays_one_argument() {
        let exe = Path::new("/Users/me/My Apps/poimen rc.app/Contents/MacOS/poimen-rc");
        let plan = relaunch_command(exe, 1).unwrap();
        assert_eq!(plan.args.len(), 5);
        assert_eq!(
            plan.args[4],
            OsString::from("/Users/me/My Apps/poimen rc.app")
        );
        assert!(!plan.args[1].to_string_lossy().contains("My Apps"));
    }

    #[test]
    fn an_executable_outside_a_bundle_has_no_relaunch() {
        assert_eq!(
            relaunch_command(Path::new("/usr/local/bin/poimen"), 1),
            None
        );
        assert_eq!(
            relaunch_command(Path::new("/x/target/debug/poimen"), 1),
            None
        );
        assert_eq!(
            relaunch_command(Path::new("/x/poimen.app/Contents/Other/poimen"), 1),
            None
        );
    }

    /// What one check of the [`FakePage`] answers: a version, up to date, or a failure.
    type Offer = Result<Option<&'static str>, &'static str>;

    /// A release page that answers the queued offers, one per check.
    #[derive(Default)]
    struct FakePage {
        offers: RefCell<VecDeque<Offer>>,
        fail_download: Cell<bool>,
        downloads: Rc<RefCell<Vec<&'static str>>>,
    }

    struct FakeRelease {
        version: &'static str,
        fails: bool,
        downloads: Rc<RefCell<Vec<&'static str>>>,
    }

    impl ReleasePage for FakePage {
        type Release = FakeRelease;

        async fn latest(&self) -> Result<Option<FakeRelease>, String> {
            let offer = self.offers.borrow_mut().pop_front().expect("one check");
            Ok(offer?.map(|version| FakeRelease {
                version,
                fails: self.fail_download.get(),
                downloads: self.downloads.clone(),
            }))
        }
    }

    impl Release for FakeRelease {
        fn info(&self) -> UpdateInfo {
            UpdateInfo {
                version: self.version.into(),
                current_version: "0.72.0".into(),
                notes: None,
                date: None,
            }
        }

        async fn install(self) -> Result<(), String> {
            self.downloads.borrow_mut().push(self.version);
            if self.fails {
                Err("HTTP 404".into())
            } else {
                Ok(())
            }
        }
    }

    fn page(offers: &[Offer]) -> FakePage {
        FakePage {
            offers: RefCell::new(offers.iter().copied().collect()),
            ..FakePage::default()
        }
    }

    /// The installed version or the error, and the version reported before the download.
    type Outcome = (Result<Option<String>, String>, Option<Option<String>>);

    /// Runs [`install_latest`].
    fn install(page: &FakePage) -> Outcome {
        let mut reported = None;
        let result = tauri::async_runtime::block_on(install_latest(page, |info| {
            reported = Some(info.map(|i| i.version));
        }));
        (result.map(|info| info.map(|i| i.version)), reported)
    }

    #[test]
    fn a_release_published_after_the_check_is_the_one_installed() {
        let page = page(&[Ok(Some("0.73.0")), Ok(Some("0.74.0"))]);
        let first = tauri::async_runtime::block_on(page.latest()).unwrap();
        assert_eq!(first.unwrap().info().version, "0.73.0");
        let (result, reported) = install(&page);
        assert_eq!(result, Ok(Some("0.74.0".into())));
        assert_eq!(reported, Some(Some("0.74.0".into())));
        assert_eq!(*page.downloads.borrow(), ["0.74.0"]);
    }

    #[test]
    fn the_attempt_after_a_failed_download_checks_again() {
        let page = page(&[Ok(Some("0.73.0")), Ok(Some("0.74.0"))]);
        page.fail_download.set(true);
        assert_eq!(install(&page).0, Err("HTTP 404".into()));
        page.fail_download.set(false);
        assert_eq!(install(&page).0, Ok(Some("0.74.0".into())));
        assert_eq!(*page.downloads.borrow(), ["0.73.0", "0.74.0"]);
    }

    #[test]
    fn nothing_is_installed_when_the_fresh_check_finds_no_update() {
        let page = page(&[Ok(None)]);
        assert_eq!(install(&page), (Ok(None), Some(None)));
        assert!(page.downloads.borrow().is_empty());
    }

    #[test]
    fn a_failed_fresh_check_installs_nothing() {
        let page = page(&[Err("offline")]);
        assert_eq!(install(&page), (Err("offline".into()), None));
        assert!(page.downloads.borrow().is_empty());
    }

    #[test]
    fn the_info_serializes_camel_case() {
        let info = UpdateInfo {
            version: "0.9.0".into(),
            current_version: "0.8.0".into(),
            notes: Some("notes".into()),
            date: None,
        };
        assert_eq!(
            serde_json::to_value(info).unwrap(),
            serde_json::json!({"version":"0.9.0","currentVersion":"0.8.0","notes":"notes","date":null})
        );
    }
}
