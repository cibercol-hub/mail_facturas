use crate::email::{AdjuntoZip, EmailProvider};
use anyhow::Result;
use async_trait::async_trait;
use base64::{engine::general_purpose, Engine as _};
use reqwest::Client;
use serde_json::Value;

pub struct GmailProvider {
    client: Client,
    token: Option<String>,
    cuenta: Option<String>,
}

impl GmailProvider {
    pub fn new() -> Self {
        Self {
            client: Client::new(),
            token: None,
            cuenta: None,
        }
    }
}

#[async_trait]
impl EmailProvider for GmailProvider {
    async fn conectar(&mut self) -> Result<()> {
        let token = crate::oauth::authenticate().await?;
        self.token = Some(token.clone());
        
        let url = "https://gmail.googleapis.com/gmail/v1/users/me/profile";
        let response: Value = self.client.get(url).bearer_auth(&token).send().await?.json().await?;
        if let Some(email) = response["emailAddress"].as_str() {
            self.cuenta = Some(email.to_string());
        } else {
            self.cuenta = Some("gmail_account".to_string());
        }
        
        Ok(())
    }

    fn obtener_cuenta(&self) -> String {
        self.cuenta.clone().unwrap_or_else(|| "default".to_string())
    }

    async fn obtener_mensajes_ids(&mut self) -> Result<Vec<String>> {
        let token = self.token.as_ref().ok_or_else(|| anyhow::anyhow!("No autenticado con Gmail"))?;
        
        let (_, gmail_date) = crate::email::obtener_fecha_corte();
        let query = format!("has:attachment filename:zip after:{}", gmail_date);
        
        let url = format!(
            "https://gmail.googleapis.com/gmail/v1/users/me/messages?q={}",
            urlencoding::encode(&query)
        );

        let response: Value = self
            .client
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

    async fn descargar_zips_mensaje(&mut self, id: &str) -> Result<Vec<AdjuntoZip>> {
        let token = self.token.as_ref().ok_or_else(|| anyhow::anyhow!("No autenticado con Gmail"))?;
        let url = format!(
            "https://gmail.googleapis.com/gmail/v1/users/me/messages/{}?format=full",
            id
        );

        let response: Value = self
            .client
            .get(&url)
            .bearer_auth(token)
            .send()
            .await?
            .json()
            .await?;

        let mut adjuntos = Vec::new();
        let payload = &response["payload"];
        if let Some(parts) = payload["parts"].as_array() {
            for part in parts {
                let filename = part["filename"].as_str().unwrap_or("");
                if filename.ends_with(".zip") {
                    let attachment_id = part["body"]["attachmentId"].as_str().unwrap_or("");
                    if attachment_id.is_empty() {
                        continue;
                    }

                    let url_adjunto = format!(
                        "https://gmail.googleapis.com/gmail/v1/users/me/messages/{}/attachments/{}",
                        id, attachment_id
                    );

                    let response_adjunto: Value = self
                        .client
                        .get(&url_adjunto)
                        .bearer_auth(token)
                        .send()
                        .await?
                        .json()
                        .await?;

                    if let Some(data) = response_adjunto["data"].as_str() {
                        let bytes = general_purpose::URL_SAFE.decode(data)?;
                        adjuntos.push(AdjuntoZip {
                            nombre_archivo: filename.to_string(),
                            datos: bytes,
                        });
                    }
                }
            }
        }
        Ok(adjuntos)
    }
}
