use serde::Deserialize;

#[derive(Debug, Deserialize)]
pub struct Settings {
    pub database_url: String,
    #[serde(default = "default_rp_id")]
    pub rp_id: String,
    #[serde(default = "default_origin")]
    pub rp_origin: String,
    #[serde(default = "default_port")]
    pub port: u16,
    #[serde(default = "default_pool_size")]
    pub database_max_connections: u32,
    #[serde(default = "default_image_storage_path")]
    pub image_storage_path: String,
    #[serde(default)]
    pub trust_proxy: bool,
}

impl Settings {
    /// Passkey cookies are `Secure`, so a plain-HTTP origin only works on
    /// localhost; anywhere else sign-in would silently never persist.
    pub fn validate_origin(origin: &url::Url) -> Result<(), String> {
        let local = matches!(origin.host_str(), Some("localhost" | "127.0.0.1" | "[::1]"));
        match origin.scheme() {
            "https" => Ok(()),
            "http" if local => Ok(()),
            _ => Err(format!(
                "RP_ORIGIN must use https unless it is localhost (got {origin})"
            )),
        }
    }

    pub fn load() -> Result<Self, config::ConfigError> {
        config::Config::builder()
            .add_source(config::Environment::default().separator("__"))
            .build()?
            .try_deserialize()
    }
}

fn default_port() -> u16 {
    3000
}
fn default_pool_size() -> u32 {
    10
}
fn default_rp_id() -> String {
    "localhost".to_owned()
}
fn default_origin() -> String {
    "http://localhost:3000".to_owned()
}
fn default_image_storage_path() -> String {
    "data/wishlist-images".to_owned()
}
