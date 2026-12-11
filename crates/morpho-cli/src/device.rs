//! What an app asks of the device (docs/polish.md §13): the permissions it
//! declares in its `Cargo.toml`, written into the Android manifest and the
//! iOS Info.plist.
//!
//! ```toml
//! [package.metadata.morpho.permissions]
//! camera = "Scan receipts with the camera."
//! location = "Show the shops near you."
//!
//! [package.metadata.morpho]
//! # Android permissions Morpho has no name for, as they are.
//! android-permissions = ["android.permission.VIBRATE"]
//! ```
//!
//! The sentence is what iOS shows in its dialog. Without the declaration
//! Android denies the permission at once, and iOS ends the app when it
//! asks.

use serde_json::Value;

use crate::util::Result;

/// A permission `morpho-permissions` knows: its name in the table, its
/// Android permissions (with the highest Android version each is for), and
/// the Info.plist key for the sentence iOS shows.
type Known = (&'static str, &'static [AndroidName], Option<&'static str>);

/// An Android permission, and the highest Android version that needs it.
type AndroidName = (&'static str, Option<u32>);

const KNOWN: &[Known] = &[
    (
        "camera",
        &[("android.permission.CAMERA", None)],
        Some("NSCameraUsageDescription"),
    ),
    (
        "microphone",
        &[("android.permission.RECORD_AUDIO", None)],
        Some("NSMicrophoneUsageDescription"),
    ),
    (
        "location",
        &[
            ("android.permission.ACCESS_FINE_LOCATION", None),
            ("android.permission.ACCESS_COARSE_LOCATION", None),
        ],
        Some("NSLocationWhenInUseUsageDescription"),
    ),
    (
        "notifications",
        &[("android.permission.POST_NOTIFICATIONS", None)],
        None,
    ),
    (
        "photos",
        &[
            ("android.permission.READ_MEDIA_IMAGES", None),
            ("android.permission.READ_EXTERNAL_STORAGE", Some(32)),
        ],
        Some("NSPhotoLibraryUsageDescription"),
    ),
    (
        "contacts",
        &[("android.permission.READ_CONTACTS", None)],
        Some("NSContactsUsageDescription"),
    ),
];

/// One `<uses-permission>`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AndroidPermission {
    pub name: String,
    /// `android:maxSdkVersion`: Android versions after it do not need it.
    pub max_sdk: Option<u32>,
}

/// What the app declares.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Device {
    pub android: Vec<AndroidPermission>,
    /// Info.plist keys and their sentences.
    pub ios: Vec<(String, String)>,
}

impl Device {
    /// Reads app `name`'s `[package.metadata.morpho]`.
    pub fn of(name: &str) -> Result<Device> {
        Device::from_metadata(&crate::layout::get().morpho_metadata(name))
    }

    pub fn from_metadata(morpho: &Value) -> Result<Device> {
        let mut device = Device::default();
        if let Some(table) = morpho.get("permissions") {
            let Some(table) = table.as_object() else {
                return Err("[package.metadata.morpho.permissions] must be a table".into());
            };
            for (key, sentence) in table {
                let Some((_, android, ios)) = KNOWN.iter().find(|(k, _, _)| *k == key.as_str())
                else {
                    let names: Vec<_> = KNOWN.iter().map(|(k, _, _)| *k).collect();
                    return Err(format!(
                        "unknown permission `{key}` in [package.metadata.morpho.permissions] \
                         (known: {})",
                        names.join(", ")
                    )
                    .into());
                };
                for (name, max_sdk) in *android {
                    device.add_android(name, *max_sdk);
                }
                if let Some(plist_key) = ios {
                    let sentence = sentence.as_str().unwrap_or("").trim();
                    if sentence.is_empty() {
                        return Err(format!(
                            "permission `{key}` needs the sentence iOS shows when it asks: \
                             {key} = \"Why the app needs it.\""
                        )
                        .into());
                    }
                    device
                        .ios
                        .push((plist_key.to_string(), sentence.to_string()));
                }
            }
        }
        if let Some(extra) = morpho.get("android-permissions") {
            let Some(list) = extra.as_array() else {
                return Err("[package.metadata.morpho] android-permissions must be a list".into());
            };
            for name in list.iter().filter_map(Value::as_str) {
                device.add_android(name, None);
            }
        }
        Ok(device)
    }

    /// Adds an Android permission once.
    pub fn add_android(&mut self, name: &str, max_sdk: Option<u32>) {
        if !self.android.iter().any(|p| p.name == name) {
            self.android.push(AndroidPermission {
                name: name.to_string(),
                max_sdk,
            });
        }
    }

    /// The `<uses-permission>` lines for the manifest.
    pub fn manifest_lines(&self) -> String {
        self.android
            .iter()
            .map(|p| match p.max_sdk {
                Some(max) => format!(
                    "    <uses-permission android:name=\"{}\" android:maxSdkVersion=\"{max}\" />\n",
                    xml(&p.name)
                ),
                None => format!(
                    "    <uses-permission android:name=\"{}\" />\n",
                    xml(&p.name)
                ),
            })
            .collect()
    }

    /// Adds the iOS sentences to an Info.plist, before its last `</dict>`.
    pub fn fill_plist(&self, plist: &str) -> String {
        if self.ios.is_empty() {
            return plist.to_string();
        }
        let Some(end) = plist.rfind("</dict>") else {
            return plist.to_string();
        };
        let entries: String = self
            .ios
            .iter()
            .map(|(key, value)| {
                format!(
                    "\t<key>{}</key>\n\t<string>{}</string>\n",
                    xml(key),
                    xml(value)
                )
            })
            .collect();
        format!("{}{entries}{}", &plist[..end], &plist[end..])
    }
}

fn xml(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn declared_permissions_reach_the_manifest_and_the_plist() {
        let device = Device::from_metadata(&json!({
            "permissions": {"camera": "Scan <receipts>.", "photos": "Pick a photo."},
            "android-permissions": ["android.permission.VIBRATE", "android.permission.CAMERA"],
        }))
        .unwrap();
        let lines = device.manifest_lines();
        assert_eq!(lines.matches("android.permission.CAMERA").count(), 1);
        assert!(lines.contains(
            r#"android:name="android.permission.READ_EXTERNAL_STORAGE" android:maxSdkVersion="32""#
        ));
        assert!(lines.contains("android.permission.VIBRATE"));
        let plist = device.fill_plist("<plist><dict>\n\t<key>A</key>\n</dict></plist>");
        assert!(plist.contains(
            "<key>NSCameraUsageDescription</key>\n\t<string>Scan &lt;receipts&gt;.</string>"
        ));
        assert!(plist.ends_with("</dict></plist>"));
        assert!(
            plist.find("NSPhotoLibraryUsageDescription").unwrap() < plist.rfind("</dict>").unwrap()
        );
    }

    #[test]
    fn notifications_need_no_sentence_but_the_others_do() {
        let device = Device::from_metadata(&json!({"permissions": {"notifications": ""}})).unwrap();
        assert!(device.ios.is_empty());
        assert!(device.manifest_lines().contains("POST_NOTIFICATIONS"));
        let err = Device::from_metadata(&json!({"permissions": {"camera": ""}})).unwrap_err();
        assert!(err.to_string().contains("sentence"));
        let err = Device::from_metadata(&json!({"permissions": {"teleport": "x"}})).unwrap_err();
        assert!(err.to_string().contains("unknown permission `teleport`"));
    }

    #[test]
    fn no_metadata_asks_for_nothing() {
        let device = Device::from_metadata(&Value::Null).unwrap();
        assert_eq!(device, Device::default());
        assert_eq!(device.fill_plist("<dict></dict>"), "<dict></dict>");
    }
}
