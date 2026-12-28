use crate::config::Paths;
use crate::error::{Error, Result};
use crate::fs;
use crate::json;
use crate::platform::Platform;

// the wiki dumps are one json document per device and build. a copy under saved/
// keeps a second restore of the same build working without the network
const KEYS_REVISION: &str = "033cbc09511de587e1ea4255e26662be543cbb51";

#[derive(Debug, Clone, Default)]
pub struct Key {
    pub image: String,
    pub filename: String,
    pub iv: String,
    pub key: String,
}

#[derive(Debug, Clone, Default)]
pub struct Keys {
    pub product: String,
    pub build: String,
    pub list: Vec<Key>,
}

impl Keys {
    pub fn get(&self, image: &str) -> Option<&Key> {
        self.list.iter().find(|key| key.image.eq_ignore_ascii_case(image))
    }

    pub fn require(&self, image: &str) -> Result<&Key> {
        self.get(image).ok_or_else(|| {
            Error::new(format!("firmware key {} is missing for {}-{}", image, self.product, self.build))
                .hint("* Check The Apple Wiki or run the firmware key proxy and try again")
        })
    }
}

pub fn fetch(paths: &Paths, platform: &Platform, product: &str, build: &str) -> Result<Keys> {
    let dir = paths.saved.join("firmware").join(product).join(build);
    fs::create_dir(&dir)?;
    let path = dir.join("keys.json");
    let bytes = if path.is_file() {
        fs::read(&path)?
    } else {
        let url = format!(
            "https://raw.githubusercontent.com/LukeZGD/Legacy-iOS-Kit-Keys/{}/{}/{}/index.html",
            KEYS_REVISION, product, build
        );
        crate::ui::log(&format!("Getting firmware keys for {}-{}: {}", product, build, url));
        let text = crate::ipsw::fetch_text(platform, &url)?;
        let bytes = text.into_bytes();
        fs::write(&path, &bytes)?;
        bytes
    };
    parse(&bytes, product, build)
}

pub fn parse(bytes: &[u8], product: &str, build: &str) -> Result<Keys> {
    let value = json::parse(bytes).map_err(|e| Error::new(format!("firmware keys are not json: {}", e)))?;
    let found_build = value.get("buildid").and_then(json::Value::as_str).unwrap_or("");
    if !found_build.is_empty() && found_build != build {
        return Err(Error::new(format!("firmware keys are for {}, expected {}", found_build, build)));
    }
    let mut keys = Keys { product: product.to_string(), build: build.to_string(), list: Vec::new() };
    for item in value.get("keys").and_then(json::Value::as_array).unwrap_or(&[]) {
        let image = item.get("image").and_then(json::Value::as_str).unwrap_or("");
        let filename = item.get("filename").and_then(json::Value::as_str).unwrap_or("");
        if image.is_empty() || filename.is_empty() {
            continue;
        }
        // a key document is remote input. a filename is used as a path below saved/,
        // so separators and parent segments are refused instead of normalized
        if filename.contains(['/', '\\']) || filename == ".." || filename == "." {
            return Err(Error::new(format!("firmware key has an unsafe filename: {}", filename)));
        }
        keys.list.push(Key {
            image: image.to_string(),
            filename: filename.to_string(),
            iv: item.get("iv").and_then(json::Value::as_str).unwrap_or("").to_string(),
            key: item.get("key").and_then(json::Value::as_str).unwrap_or("").to_string(),
        });
    }
    if keys.list.is_empty() {
        return Err(Error::new(format!("no firmware keys for {}-{}", product, build)));
    }
    Ok(keys)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_key_document() {
        let text = br#"{"buildid":"14G60","keys":[{"image":"iBSS","filename":"iBSS.n71.RELEASE.im4p","iv":"aa","key":"bb"}]}"#;
        let keys = parse(text, "iPhone8,1", "14G60").unwrap();
        assert_eq!(keys.require("iBSS").unwrap().filename, "iBSS.n71.RELEASE.im4p");
        assert!(parse(text, "iPhone8,1", "15A").is_err());
    }
}
