//! Service playlists stored as `.service` JSON.

use std::path::Path;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ItemType {
    #[serde(rename = "bible")]
    Bible,
    Song,
    Media,
    #[serde(rename = "youtube")]
    YouTube,
    #[serde(rename = "powerpoint")]
    PowerPoint,
}

impl ItemType {
    pub fn label(self) -> &'static str {
        match self {
            ItemType::Bible => "Bible",
            ItemType::Song => "Song",
            ItemType::Media => "Media",
            ItemType::YouTube => "YouTube",
            ItemType::PowerPoint => "PowerPoint",
        }
    }
}

fn string_or_default<'de, D>(deserializer: D) -> Result<String, D::Error>
where
    D: serde::Deserializer<'de>,
{
    Ok(Value::deserialize(deserializer)?
        .as_str()
        .unwrap_or_default()
        .to_string())
}

fn object_or_default<'de, D>(deserializer: D) -> Result<Map<String, Value>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    Ok(Value::deserialize(deserializer)?
        .as_object()
        .cloned()
        .unwrap_or_default())
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum MediaObsOverride {
    /// Live Stream output shows the same visual media as the projector.
    #[default]
    Original,
    /// Live Stream output shows another image/video while the projector keeps the original media.
    Media(String),
    /// Live Stream output shows custom text using the Live Stream overlay text style.
    Text(String),
    /// Live Stream output shows nothing while the projector keeps the original media.
    Hidden,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Item {
    #[serde(rename = "type")]
    pub kind: ItemType,
    #[serde(default, deserialize_with = "string_or_default")]
    pub title: String,
    #[serde(default, deserialize_with = "string_or_default")]
    pub reference: String,
    #[serde(default, deserialize_with = "object_or_default")]
    pub data: Map<String, Value>,
}

impl Item {
    /// Per-playlist-item override for what the Live Stream overlay shows for media.
    pub fn media_obs_override(&self) -> MediaObsOverride {
        if self.kind != ItemType::Media {
            return MediaObsOverride::Original;
        }
        let Some(obs) = self.data.get("obs").and_then(Value::as_object) else {
            return MediaObsOverride::Original;
        };
        match obs.get("mode").and_then(Value::as_str).unwrap_or_default() {
            "media" => obs
                .get("media")
                .and_then(Value::as_str)
                .filter(|path| !path.trim().is_empty())
                .map(|path| MediaObsOverride::Media(path.to_string()))
                .unwrap_or_default(),
            "text" => MediaObsOverride::Text(
                obs.get("text")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string(),
            ),
            "hidden" => MediaObsOverride::Hidden,
            _ => MediaObsOverride::Original,
        }
    }

    pub fn set_media_obs_override(&mut self, value: MediaObsOverride) {
        if matches!(value, MediaObsOverride::Original) {
            self.data.remove("obs");
            return;
        }
        let mut obs = Map::new();
        match value {
            MediaObsOverride::Original => {}
            MediaObsOverride::Media(path) => {
                obs.insert("mode".into(), Value::String("media".into()));
                obs.insert("media".into(), Value::String(path));
            }
            MediaObsOverride::Text(text) => {
                obs.insert("mode".into(), Value::String("text".into()));
                obs.insert("text".into(), Value::String(text));
            }
            MediaObsOverride::Hidden => {
                obs.insert("mode".into(), Value::String("hidden".into()));
            }
        }
        self.data.insert("obs".into(), Value::Object(obs));
    }

    /// What lists show: the title (or the reference when there is none), never a file
    /// extension or a full path — media shows the bare file name, like the original.
    pub fn display_title(&self) -> String {
        let raw = if self.title.trim().is_empty() {
            self.reference.as_str()
        } else {
            self.title.as_str()
        };
        if self.kind == ItemType::Media {
            let name = std::path::Path::new(raw)
                .file_stem()
                .map(|s| s.to_string_lossy().into_owned())
                .filter(|s| !s.is_empty());
            if let Some(name) = name {
                return name;
            }
        }
        raw.to_string()
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Playlist {
    #[serde(default = "version")]
    pub version: String,
    #[serde(default)]
    pub items: Vec<Item>,
    #[serde(default, flatten)]
    pub extra: Map<String, Value>,
}

fn version() -> String {
    "1.0".into()
}

impl Playlist {
    pub fn load(path: &Path) -> Result<Playlist, String> {
        let text = std::fs::read_to_string(path)
            .map_err(|e| format!("Cannot open {}: {e}", path.display()))?;
        Self::parse(&text)
    }

    /// Unknown item types are skipped rather than failing the whole service.
    pub fn parse(text: &str) -> Result<Playlist, String> {
        let raw: Value =
            serde_json::from_str(text).map_err(|e| format!("Invalid service file: {e}"))?;
        let items = raw
            .get("items")
            .and_then(Value::as_array)
            .map(|a| {
                a.iter()
                    .filter_map(|v| serde_json::from_value::<Item>(v.clone()).ok())
                    .collect()
            })
            .unwrap_or_default();
        let mut extra = raw.as_object().cloned().unwrap_or_default();
        extra.remove("version");
        extra.remove("items");
        Ok(Playlist {
            version: version(),
            items,
            extra,
        })
    }

    pub fn save(&self, path: &Path) -> Result<(), String> {
        let mut p = self.clone();
        p.version = version();
        let text = serde_json::to_string_pretty(&p).map_err(|e| e.to_string())?;
        std::fs::write(path, text).map_err(|e| format!("Cannot save {}: {e}", path.display()))
    }

    pub fn move_item(&mut self, from: usize, to: usize) {
        if from < self.items.len() && to < self.items.len() && from != to {
            let it = self.items.remove(from);
            self.items.insert(to, it);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip() {
        let p = Playlist::parse(r#"{"version":"1.0","items":[{"type":"bible","title":"A","reference":"John 3:16","data":{}},{"type":"weird"},{"type":"youtube","title":"Y","reference":"u","data":{"url":"x"}}]}"#).unwrap();
        assert_eq!(p.items.len(), 2);
        assert_eq!(p.items[1].kind, ItemType::YouTube);
        let s = serde_json::to_string(&p).unwrap();
        assert!(s.contains("\"type\":\"youtube\""));
        assert_eq!(Playlist::parse(&s).unwrap(), p);
    }

    #[test]
    fn malformed_item_fields_do_not_drop_items() {
        let p = Playlist::parse(
            r#"{"items":[{"type":"song","title":null,"reference":42,"data":null}]}"#,
        )
        .unwrap();
        assert_eq!(p.items.len(), 1);
        assert_eq!(p.items[0].kind, ItemType::Song);
        assert!(p.items[0].data.is_empty());
    }

    #[test]
    fn preserves_service_notes() {
        let p = Playlist::parse(
            r#"{"version":"1.0","items":[],"notes":{"currentPage":0,"pages":["notes"]}}"#,
        )
        .unwrap();
        let s = serde_json::to_string(&p).unwrap();
        assert!(s.contains("\"notes\""));
        assert!(s.contains("\"pages\""));
    }

    #[test]
    fn media_obs_override_round_trip() {
        let mut item = Item {
            kind: ItemType::Media,
            title: "Opening".into(),
            reference: "/media/opening.mp4".into(),
            data: Default::default(),
        };
        assert_eq!(item.media_obs_override(), MediaObsOverride::Original);
        item.set_media_obs_override(MediaObsOverride::Text("Welcome".into()));
        assert_eq!(
            item.media_obs_override(),
            MediaObsOverride::Text("Welcome".into())
        );
        let encoded = serde_json::to_string(&item).unwrap();
        assert!(encoded.contains("\"obs\""));
        let decoded: Item = serde_json::from_str(&encoded).unwrap();
        assert_eq!(
            decoded.media_obs_override(),
            MediaObsOverride::Text("Welcome".into())
        );
        item.set_media_obs_override(MediaObsOverride::Original);
        assert!(!item.data.contains_key("obs"));
    }

    #[test]
    fn display_title_hides_paths_and_extensions() {
        let media = Item {
            kind: ItemType::Media,
            title: "hero.png".into(),
            reference: "/lib/media/hero.png".into(),
            data: Default::default(),
        };
        assert_eq!(media.display_title(), "hero");
        let media_path = Item {
            kind: ItemType::Media,
            title: String::new(),
            reference: "/lib/media/clip.mp4".into(),
            data: Default::default(),
        };
        assert_eq!(media_path.display_title(), "clip");
        let song = Item {
            kind: ItemType::Song,
            title: "Amazing Grace".into(),
            reference: "Amazing Grace".into(),
            data: Default::default(),
        };
        assert_eq!(song.display_title(), "Amazing Grace");
    }
}
