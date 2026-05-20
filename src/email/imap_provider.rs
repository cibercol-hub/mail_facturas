use crate::email::{AdjuntoZip, EmailProvider};
use anyhow::Result;
use async_trait::async_trait;
use std::env;

pub struct ImapProvider {
    server: String,
    port: u16,
    user: String,
    pass: String,
}

impl ImapProvider {
    pub fn new() -> Result<Self> {
        let server = env::var("IMAP_SERVER").unwrap_or_else(|_| "imap.zoho.com".to_string());
        let port = env::var("IMAP_PORT")
            .unwrap_or_else(|_| "993".to_string())
            .parse::<u16>()
            .unwrap_or(993);
        let user = env::var("IMAP_USER").map_err(|_| anyhow::anyhow!("Falta IMAP_USER en .env"))?;
        let pass = env::var("IMAP_PASS").map_err(|_| anyhow::anyhow!("Falta IMAP_PASS en .env"))?;

        Ok(Self {
            server,
            port,
            user,
            pass,
        })
    }
}

#[async_trait]
impl EmailProvider for ImapProvider {
    async fn conectar(&mut self) -> Result<()> {
        let server = self.server.clone();
        let port = self.port;
        let user = self.user.clone();
        let pass = self.pass.clone();

        tokio::task::spawn_blocking(move || -> Result<()> {
            let tls = native_tls::TlsConnector::builder().build()?;
            let client = imap::connect((server.as_str(), port), server.as_str(), &tls)?;
            let mut session = client.login(user, pass).map_err(|e| e.0)?;
            session.logout()?;
            Ok(())
        })
        .await??;

        Ok(())
    }

    fn obtener_cuenta(&self) -> String {
        self.user.clone()
    }

    async fn obtener_mensajes_ids(&mut self) -> Result<Vec<String>> {
        let server = self.server.clone();
        let port = self.port;
        let user = self.user.clone();
        let pass = self.pass.clone();

        tokio::task::spawn_blocking(move || -> Result<Vec<String>> {
            let tls = native_tls::TlsConnector::builder().build()?;
            let client = imap::connect((server.as_str(), port), server.as_str(), &tls)?;
            let mut session = client.login(user, pass).map_err(|e| e.0)?;
            
            session.select("INBOX")?;
            
            let (imap_date, _) = crate::email::obtener_fecha_corte();
            let query = format!("SINCE \"{}\"", imap_date);
            let uids = session.uid_search(&query)?;
            
            let mut ids = Vec::new();
            for uid in uids {
                ids.push(uid.to_string());
            }

            session.logout()?;
            Ok(ids)
        })
        .await?
    }

    async fn descargar_zips_mensaje(&mut self, id: &str) -> Result<Vec<AdjuntoZip>> {
        let server = self.server.clone();
        let port = self.port;
        let user = self.user.clone();
        let pass = self.pass.clone();
        let uid = id.to_string();

        tokio::task::spawn_blocking(move || -> Result<Vec<AdjuntoZip>> {
            let tls = native_tls::TlsConnector::builder().build()?;
            let client = imap::connect((server.as_str(), port), server.as_str(), &tls)?;
            let mut session = client.login(user, pass).map_err(|e| e.0)?;
            
            session.select("INBOX")?;
            
            let messages = session.uid_fetch(&uid, "RFC822")?;
            let mut adjuntos = Vec::new();

            for msg in messages.iter() {
                if let Some(body) = msg.body() {
                    if let Ok(parsed_mail) = mailparse::parse_mail(body) {
                        extraer_adjuntos_zip(&parsed_mail, &mut adjuntos);
                    }
                }
            }

            session.logout()?;
            Ok(adjuntos)
        })
        .await?
    }
}

fn extraer_adjuntos_zip(part: &mailparse::ParsedMail, adjuntos: &mut Vec<AdjuntoZip>) {
    use mailparse::MailHeaderMap;
    
    let disposition = part.get_content_disposition();
    let is_attachment = disposition.disposition == mailparse::DispositionType::Attachment;
    
    // Algunos clientes envían adjuntos inline, revisamos el nombre de archivo de todos modos
    let filename = disposition.params.get("filename").cloned().or_else(|| {
        part.get_headers().get_first_value("Content-Type").and_then(|ct| {
            if ct.contains("name=") {
                let parts: Vec<&str> = ct.split("name=").collect();
                if parts.len() > 1 {
                    let mut name = parts[1].trim_matches('"').to_string();
                    if name.ends_with(';') {
                        name.pop();
                    }
                    Some(name)
                } else {
                    None
                }
            } else {
                None
            }
        })
    });

    if let Some(name) = filename {
        if name.to_lowercase().ends_with(".zip") {
            if let Ok(body) = part.get_body_raw() {
                adjuntos.push(AdjuntoZip {
                    nombre_archivo: name,
                    datos: body,
                });
            }
        }
    }

    for subpart in &part.subparts {
        extraer_adjuntos_zip(subpart, adjuntos);
    }
}
