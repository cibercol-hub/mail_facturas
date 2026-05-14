// src/gmail.rs

use anyhow::Result;
use base64::{engine::general_purpose, Engine as _};
use reqwest::Client;
use serde_json::Value;

pub async fn buscar_mensajes(token: &str) -> Result<Vec<String>> {
    let client = Client::new();

    let query = "has:attachment filename:zip newer_than:1y";

    let url = format!(
        "https://gmail.googleapis.com/gmail/v1/users/me/messages?q={}",
        urlencoding::encode(query)
    );

    let response: Value = client
        .get(&url)
        .bearer_auth(token)
        .send()
        .await?
        .json()
        .await?;

    let mut ids = Vec::new();

    if let Some(messages) = response["messages"].as_array() {
        for msg in messages {
            if let Some(id) = msg["id"].as_str() {
                ids.push(id.to_string());
            }
        }
    }

    Ok(ids)
}

pub async fn descargar_mensaje(
    token: &str,
    message_id: &str,
) -> Result<Value> {
    let client = Client::new();

    let url = format!(
        "https://gmail.googleapis.com/gmail/v1/users/me/messages/{}?format=full",
        message_id
    );

    let response: Value = client
        .get(&url)
        .bearer_auth(token)
        .send()
        .await?
        .json()
        .await?;

    Ok(response)
}

pub async fn descargar_adjunto(
    token: &str,
    message_id: &str,
    attachment_id: &str,
) -> Result<Vec<u8>> {
    let client = Client::new();

    let url = format!(
        "https://gmail.googleapis.com/gmail/v1/users/me/messages/{}/attachments/{}",
        message_id,
        attachment_id
    );

    let response: Value = client
        .get(&url)
        .bearer_auth(token)
        .send()
        .await?
        .json()
        .await?;

    let data = response["data"]
        .as_str()
        .ok_or_else(|| anyhow::anyhow!("Adjunto sin data"))?;

    let bytes = general_purpose::URL_SAFE.decode(data)?;

    Ok(bytes)
}
