use anyhow::{Context, Result};
use percent_encoding::percent_decode_str;
use url::Url;

#[allow(dead_code)]
pub struct MagnetLink {
    pub info_hash: [u8; 20],
    pub name: Option<String>,
    pub trackers: Vec<String>,
}

impl MagnetLink {
    pub fn from_urn(urn_str: impl AsRef<str>) -> Result<MagnetLink> {
        let urn = Url::parse(urn_str.as_ref()).context("Failed to parse magnet link")?;

        let info_hash_str = urn
            .query_pairs()
            .find(|(key, _)| key == "xt")
            .context("Missing 'xt' parameter in magnet link")?
            .1;
        let info_hash_str = info_hash_str
            .strip_prefix("urn:btih:")
            .context("Invalid 'xt' parameter format in magnet link")?;
        let info_hash =
            hex::decode(info_hash_str).context("Failed to decode info hash from magnet link")?;
        let info_hash: [u8; 20] = info_hash
            .try_into()
            .expect("Info hash must be exactly 20 bytes");

        let name = urn
            .query_pairs()
            .find(|(key, _)| key == "dn")
            .map(|param| param.1.to_string())
            .and_then(|name| {
                percent_decode_str(name.as_str())
                    .decode_utf8()
                    .context("Failed to decode name from magnet link")
                    .map(|name| name.to_string())
                    .ok()
            });

        let trackers = urn
            .query_pairs()
            .filter(|(key, _)| key == "tr")
            .map(|(_, value)| value.to_string())
            .filter_map(|tracker| {
                percent_decode_str(tracker.as_str())
                    .decode_utf8()
                    .map(|s| s.to_string())
                    .ok()
            })
            .collect::<Vec<_>>();
        Ok(MagnetLink {
            info_hash,
            name,
            trackers,
        })
    }

    pub fn get_tracker(&self) -> &str {
      self.trackers.first().expect("No trackers in magnet link")
    }
}
