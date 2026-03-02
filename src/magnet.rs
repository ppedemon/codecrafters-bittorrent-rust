use anyhow::{Context, Result};
use url::Url;

#[allow(dead_code)]
pub struct MagnetLink {
  pub info_hash: [u8; 20],
  pub name: Option<String>,
  pub trackers: Vec<String>,
}

impl MagnetLink {
  pub fn from_urn(urn_str: impl AsRef<str>) -> Result<()> {
    let urn = Url::parse(urn_str.as_ref()).context("Failed to parse magnet link")?;

    let info_hash_str = urn
      .query_pairs()
      .find(|(key, _)| key == "xt")
      .context("Missing 'xt' parameter in magnet link")?
      .1;
    let info_hash_str = info_hash_str
      .strip_prefix("urn:btih:")
      .context("Invalid 'xt' parameter format in magnet link")?;
    
    println!("Info hash string: {}", info_hash_str);
    println!("Parsed magnet link: {:?}", urn);
    Ok(())
  }
}
