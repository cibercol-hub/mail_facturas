use std::fs;
use std::path::Path;
use serde::{Deserialize, Serialize};

pub const CONFIG_FILENAME: &str = "google_sheets.json";

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct GoogleSheetsConfig {
    pub spreadsheet_id: Option<String>,
    pub consolidado_spreadsheet_id: Option<String>,
}

pub fn spreadsheet_url(spreadsheet_id: &str) -> String {
    format!("https://docs.google.com/spreadsheets/d/{}/edit", spreadsheet_id)
}

pub fn load_config() -> GoogleSheetsConfig {
    let path = Path::new(CONFIG_FILENAME);
    if !path.exists() {
        return GoogleSheetsConfig::default();
    }
    match fs::read_to_string(path) {
        Ok(contents) => serde_json::from_str(&contents).unwrap_or_default(),
        Err(_) => GoogleSheetsConfig::default(),
    }
}

pub fn save_config(config: &GoogleSheetsConfig) -> Result<(), Box<dyn std::error::Error>> {
    let json = serde_json::to_string_pretty(config)?;
    fs::write(CONFIG_FILENAME, json)?;
    Ok(())
}
