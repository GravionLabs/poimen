//! The key store of Android: the Kotlin class `DeviceKeyPlugin` in `gen/android` encrypts the
//! key with a non-exportable AES-256-GCM key of the Android Keystore and keeps the ciphertext in
//! `noBackupFilesDir`. This side maps its answers to a [`KeySlot`]; the mapping and the plugin's
//! refusal of the webview are compiled for the host tests too.
//!
//! No text of the plugin, of Tauri or of serde goes into an error: any of them could quote a
//! request or an answer, and both carry the key.

#![cfg_attr(not(target_os = "android"), allow(dead_code))]

use std::time::Duration;

use serde_json::{Value, json};
use tauri::Runtime;
use tauri::plugin::Builder;

use super::{KeySlot, Stored};

/// The name of the plugin; its commands are `plugin:device-key|<command>`.
const PLUGIN: &str = "device-key";

/// What the webview gets for every command of the plugin.
const REFUSED: &str = "the device key store has no commands for the webview";

/// How long a call to the plugin may take. The Keystore answers in milliseconds; this only keeps
/// a hung call from blocking the app for ever.
const TIMEOUT: Duration = Duration::from_secs(15);

#[derive(Debug, PartialEq)]
pub enum CallError {
    Unavailable,
    Timeout,
    Failed,
}

/// One call to the Kotlin plugin.
pub trait Bridge: Send + Sync {
    fn call(&self, command: &'static str, args: Value) -> Result<Value, CallError>;
}

pub struct AndroidSlot<B>(pub B);

fn text(error: CallError, action: &str) -> String {
    match error {
        CallError::Unavailable => "the Android key store is not available".into(),
        CallError::Timeout => "the Android key store did not answer in time".into(),
        CallError::Failed => format!("the Android key store could not {action} the device key"),
    }
}

impl<B: Bridge> KeySlot for AndroidSlot<B> {
    fn load(&self) -> Result<Stored, String> {
        let answer = self
            .0
            .call("load", Value::Null)
            .map_err(|e| text(e, "read"))?;
        match answer.get("status").and_then(Value::as_str) {
            Some("found") => match answer.get("key").and_then(Value::as_str) {
                Some(key) if !key.is_empty() => Ok(Stored::Key(key.to_owned())),
                _ => Err(text(CallError::Failed, "read")),
            },
            Some("notFound") => Ok(Stored::Missing),
            Some("unreadable") => Ok(Stored::Unreadable),
            _ => Err(text(CallError::Failed, "read")),
        }
    }

    fn store(&self, key: &str) -> Result<(), String> {
        self.0
            .call("store", json!({ "key": key }))
            .map(drop)
            .map_err(|e| text(e, "store"))
    }
}

/// The plugin without its Android half: it takes every command the webview sends. Tauri hands a
/// plugin command that no Rust handler takes to the mobile plugin, so without this handler the
/// webview could call `load` and read the key.
fn builder<R: Runtime>() -> Builder<R> {
    Builder::new(PLUGIN).invoke_handler(|invoke| {
        invoke.resolver.reject(REFUSED);
        true
    })
}

/// Waits `timeout` for `call`, which runs on a thread of its own: Tauri's call to a mobile plugin
/// has no timeout. A call that answers later is dropped; the plugin runs its calls one after the
/// other, so it cannot overtake a newer one.
fn within<T: Send + 'static>(
    timeout: Duration,
    call: impl FnOnce() -> Result<T, CallError> + Send + 'static,
) -> Result<T, CallError> {
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = tx.send(call());
    });
    match rx.recv_timeout(timeout) {
        Ok(result) => result,
        Err(std::sync::mpsc::RecvTimeoutError::Timeout) => Err(CallError::Timeout),
        Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => Err(CallError::Failed),
    }
}

#[cfg(target_os = "android")]
pub use plugin::{PluginBridge, init};

#[cfg(target_os = "android")]
mod plugin {
    use std::sync::OnceLock;

    use serde_json::Value;
    use tauri::plugin::{PluginHandle, TauriPlugin};

    use super::{Bridge, CallError, TIMEOUT, builder, within};

    static HANDLE: OnceLock<PluginHandle<tauri::Wry>> = OnceLock::new();

    /// The app-internal plugin of the device key.
    pub fn init() -> TauriPlugin<tauri::Wry> {
        builder()
            .setup(|_app, api| {
                match api
                    .register_android_plugin("dev.gravionlabs.poimen.mobile", "DeviceKeyPlugin")
                {
                    Ok(handle) => {
                        let _ = HANDLE.set(handle);
                    }
                    // The app still starts; the device key reports the error.
                    Err(_) => eprintln!("poimen: the device key plugin is not registered"),
                }
                Ok(())
            })
            .build()
    }

    pub struct PluginBridge;

    impl Bridge for PluginBridge {
        fn call(&self, command: &'static str, args: Value) -> Result<Value, CallError> {
            let handle = HANDLE.get().ok_or(CallError::Unavailable)?.clone();
            within(TIMEOUT, move || {
                handle
                    .run_mobile_plugin::<Value>(command, args)
                    .map_err(|_| CallError::Failed)
            })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    use poimen_link::StaticKey;

    use crate::keystore::{DeviceKeyStore, PlatformKeyStore};

    /// The Kotlin plugin in memory: answers `load` from what `store` wrote, or with `answer`.
    #[derive(Default)]
    struct FakePlugin {
        answer: Mutex<Option<Result<Value, CallError>>>,
        calls: Mutex<Vec<(&'static str, Value)>>,
        stored: Mutex<Option<String>>,
    }

    impl Bridge for FakePlugin {
        fn call(&self, command: &'static str, args: Value) -> Result<Value, CallError> {
            self.calls.lock().unwrap().push((command, args.clone()));
            if let Some(answer) = self.answer.lock().unwrap().take() {
                return answer;
            }
            match command {
                "load" => Ok(match &*self.stored.lock().unwrap() {
                    Some(key) => json!({ "status": "found", "key": key }),
                    None => json!({ "status": "notFound" }),
                }),
                "store" => {
                    let key = args["key"].as_str().unwrap().to_owned();
                    *self.stored.lock().unwrap() = Some(key);
                    Ok(Value::Null)
                }
                _ => Err(CallError::Failed),
            }
        }
    }

    fn answering(answer: Result<Value, CallError>) -> AndroidSlot<FakePlugin> {
        AndroidSlot(FakePlugin {
            answer: Mutex::new(Some(answer)),
            ..FakePlugin::default()
        })
    }

    fn load(answer: Value) -> Result<Stored, String> {
        answering(Ok(answer)).load()
    }

    #[test]
    fn a_found_key_is_returned() {
        assert!(load(json!({ "status": "found", "key": "k1" })) == Ok(Stored::Key("k1".into())));
    }

    #[test]
    fn a_missing_key_is_missing() {
        assert!(load(json!({ "status": "notFound" })) == Ok(Stored::Missing));
    }

    #[test]
    fn an_undecryptable_key_is_unreadable() {
        assert!(load(json!({ "status": "unreadable" })) == Ok(Stored::Unreadable));
    }

    #[test]
    fn an_answer_of_another_shape_is_an_error_without_the_key() {
        for answer in [
            json!(null),
            json!({}),
            json!({ "status": "found" }),
            json!({ "status": "found", "key": "" }),
            json!({ "status": "k1status" }),
            json!({ "key": "k1key" }),
            json!("k1raw"),
        ] {
            let e = load(answer).err().unwrap();
            assert_eq!(e, "the Android key store could not read the device key");
        }
    }

    #[test]
    fn failures_map_to_fixed_texts() {
        let e = answering(Err(CallError::Failed)).load().err().unwrap();
        assert_eq!(e, "the Android key store could not read the device key");
        let e = answering(Err(CallError::Failed)).store("k1").unwrap_err();
        assert_eq!(e, "the Android key store could not store the device key");
        let e = answering(Err(CallError::Unavailable)).load().err().unwrap();
        assert_eq!(e, "the Android key store is not available");
        let e = answering(Err(CallError::Timeout)).store("k1").unwrap_err();
        assert_eq!(e, "the Android key store did not answer in time");
    }

    #[test]
    fn the_requests_carry_the_key_only_to_store_it() {
        let slot = AndroidSlot(FakePlugin::default());
        slot.load().unwrap();
        slot.store("k1").unwrap();
        assert_eq!(
            *slot.0.calls.lock().unwrap(),
            [("load", Value::Null), ("store", json!({ "key": "k1" }))]
        );
    }

    #[test]
    fn the_key_store_keeps_the_key_through_the_plugin() {
        let first = PlatformKeyStore::new(AndroidSlot(FakePlugin::default()));
        let key = first.device_key().unwrap();
        let ciphertext = first.slot.0.stored.lock().unwrap().clone();
        // A restart: a new store over what the plugin kept.
        let plugin = FakePlugin {
            stored: Mutex::new(ciphertext),
            ..FakePlugin::default()
        };
        let second = PlatformKeyStore::new(AndroidSlot(plugin));
        assert_eq!(second.device_key().unwrap().public(), key.public());
        assert_eq!(second.slot.0.calls.lock().unwrap().len(), 1);
    }

    #[test]
    fn an_undecryptable_key_is_replaced_through_the_plugin() {
        let store = PlatformKeyStore::new(answering(Ok(json!({ "status": "unreadable" }))));
        let key = store.device_key().unwrap();
        let stored = store.slot.0.stored.lock().unwrap().clone().unwrap();
        assert_eq!(
            StaticKey::from_file_text(&stored).unwrap().public(),
            key.public()
        );
    }

    #[test]
    fn a_rejected_load_keeps_the_stored_key() {
        // The plugin rejects `load` for a failure that may pass (a busy Keystore).
        let reading = PlatformKeyStore::new(answering(Err(CallError::Failed)));
        assert!(reading.stored_key().is_err());
        let pairing = PlatformKeyStore::new(answering(Err(CallError::Failed)));
        assert!(pairing.device_key().is_err());
        assert_eq!(pairing.slot.0.calls.lock().unwrap().len(), 1, "no store");
    }

    #[test]
    fn a_call_that_does_not_answer_times_out() {
        let (release, wait) = std::sync::mpsc::channel::<()>();
        let result = within(Duration::from_millis(20), move || {
            let _ = wait.recv();
            Ok(())
        });
        assert_eq!(result, Err(CallError::Timeout));
        drop(release);
    }

    #[test]
    fn a_call_that_answers_is_passed_on() {
        assert_eq!(within(TIMEOUT, || Ok(7)), Ok(7));
        assert_eq!(
            within::<()>(TIMEOUT, || Err(CallError::Failed)),
            Err(CallError::Failed)
        );
    }

    #[test]
    fn the_app_capabilities_refuse_the_webview_every_command_of_the_registered_plugin() {
        use tauri::ipc::{CallbackFn, InvokeBody};
        use tauri::test::{INVOKE_KEY, get_ipc_response, mock_builder};
        use tauri::webview::InvokeRequest;

        // The app's own capabilities: none of them may open the plugin to the webview.
        let app = mock_builder()
            .plugin(builder().build())
            .build(tauri::generate_context!(test = true))
            .unwrap();
        let webview = tauri::WebviewWindowBuilder::new(&app, "main", Default::default())
            .build()
            .unwrap();
        for command in ["load", "store", "delete", "anything"] {
            let response = get_ipc_response(
                &webview,
                InvokeRequest {
                    cmd: format!("plugin:{PLUGIN}|{command}"),
                    callback: CallbackFn(0),
                    error: CallbackFn(1),
                    url: "tauri://localhost".parse().unwrap(),
                    body: InvokeBody::default(),
                    headers: Default::default(),
                    invoke_key: INVOKE_KEY.to_string(),
                },
            );
            let error = response.unwrap_err();
            // The app's ACL refuses first. The plugin's own handler, which refuses with
            // `REFUSED`, cannot be reached from a test: letting a command through the ACL takes
            // a permission of the plugin, which it must never have, and Tauri builds no `Invoke`
            // outside its IPC.
            let denied = format!("{PLUGIN}.{command} not allowed. Plugin not found");
            assert_eq!(error.as_str(), Some(denied.as_str()), "{command}");
        }
        // The refusal is of the plugin the app registers, not of a name it does not know.
        assert!(app.handle().remove_plugin(PLUGIN));
    }

    #[test]
    fn backups_leave_the_ciphertext_out() {
        let main = concat!(env!("CARGO_MANIFEST_DIR"), "/gen/android/app/src/main");
        let read = |path: &str| std::fs::read_to_string(format!("{main}/{path}")).unwrap();
        let manifest = read("AndroidManifest.xml");
        assert!(manifest.contains(r#"android:dataExtractionRules="@xml/data_extraction_rules""#));
        assert!(manifest.contains(r#"android:fullBackupContent="@xml/backup_rules""#));
        let exclude = r#"<exclude domain="root" path="no_backup/" />"#;
        let rules = read("res/xml/data_extraction_rules.xml");
        for section in ["cloud-backup", "device-transfer"] {
            let start = rules.find(&format!("<{section}>")).unwrap();
            let end = rules.find(&format!("</{section}>")).unwrap();
            assert!(rules[start..end].contains(exclude), "{section}");
        }
        assert!(read("res/xml/backup_rules.xml").contains(exclude));
    }

    /// The plugin's sources. `KeyLossTest.kt` runs the classification on the JVM (Gradle's unit
    /// tests); these guards keep the plugin calling it.
    const PLUGIN_SOURCE: &str = include_str!(
        "../../gen/android/app/src/main/java/dev/gravionlabs/poimen/mobile/DeviceKeyPlugin.kt"
    );
    const KEY_LOSS_SOURCE: &str = include_str!(
        "../../gen/android/app/src/main/java/dev/gravionlabs/poimen/mobile/KeyLoss.kt"
    );

    /// The classes a Kotlin `fun name` of `KeyLoss.kt` checks with `e is`.
    fn key_loss_classes(name: &str) -> Vec<&'static str> {
        let start = KEY_LOSS_SOURCE
            .find(&format!("fun {name}("))
            .unwrap_or_else(|| panic!("no fun {name}"));
        let line = KEY_LOSS_SOURCE[start..].lines().next().unwrap();
        let mut classes: Vec<&str> = line
            .split("e is ")
            .skip(1)
            .map(|rest| rest.split_whitespace().next().unwrap())
            .collect();
        classes.sort_unstable();
        classes
    }

    #[test]
    fn the_plugin_answers_unreadable_only_for_a_key_lost_for_good() {
        // `UnrecoverableKeyException` is no such failure: `KeyStore.getKey` wraps every
        // temporary keystore2 error in it since Android 12. It must reach the core as an error.
        assert_eq!(
            key_loss_classes("invalidated"),
            ["KeyPermanentlyInvalidatedException"]
        );
        let lost = KEY_LOSS_SOURCE
            .lines()
            .find(|l| l.contains("fun lostForGood("))
            .unwrap();
        assert!(
            lost.contains("invalidated(e) || e is AEADBadTagException"),
            "{lost}"
        );
        assert_eq!(key_loss_classes("lostForGood"), ["AEADBadTagException"]);
        assert!(!PLUGIN_SOURCE.contains("UnrecoverableKeyException"));

        let read = PLUGIN_SOURCE
            .split("private fun read()")
            .nth(1)
            .and_then(|rest| rest.split("private fun encrypt").next())
            .unwrap();
        let catches: Vec<&str> = read.lines().filter(|l| l.contains("catch (")).collect();
        assert_eq!(
            catches,
            [
                "        } catch (e: FileNotFoundException) {",
                "        } catch (e: Exception) {"
            ]
        );
        assert!(
            read.contains(
                "throw if (e is Unreadable || KeyLoss.lostForGood(e)) Unreadable() else e"
            )
        );
    }

    #[test]
    fn the_plugin_replaces_only_an_invalidated_key() {
        // Deleting the alias on a temporary error would destroy a good key.
        let write = PLUGIN_SOURCE.split("private fun write(").nth(1).unwrap();
        let write = &write[..write.find("val file = AtomicFile").unwrap()];
        assert!(
            write.contains("if (!KeyLoss.invalidated(e)) throw e"),
            "{write}"
        );
        assert_eq!(write.matches("deleteEntry(ALIAS)").count(), 1);
        assert_eq!(write.matches("catch (").count(), 1);
    }

    #[test]
    fn the_plugin_keeps_the_ciphertext_in_no_backup_files() {
        let plugin = PLUGIN_SOURCE;
        assert!(plugin.contains("File(activity.noBackupFilesDir, FILE)"));
        assert!(plugin.contains("AtomicFile(file())"));
        assert!(plugin.contains(".setKeySize(256)"));
        // The commands the Rust side calls.
        assert!(plugin.contains("fun load(invoke: Invoke)"));
        assert!(plugin.contains("fun store(invoke: Invoke)"));
    }
}
