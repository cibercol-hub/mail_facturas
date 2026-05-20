// src/main.rs

mod email;
mod models;
mod oauth;
mod parser;

use anyhow::Result;
use std::env;
use std::fs::File;
use std::io::Read;
use zip::ZipArchive;
use email::{EmailProvider, gmail_provider::GmailProvider, imap_provider::ImapProvider};

#[tokio::main]
async fn main() -> Result<()> {
    dotenv::dotenv().ok();

    println!("====================================");
    println!(" Facturas DIAN Correo");
    println!("====================================");

    let provider_type = env::var("EMAIL_PROVIDER").unwrap_or_else(|_| "gmail".to_string());
    
    let mut provider: Box<dyn EmailProvider> = match provider_type.to_lowercase().as_str() {
        "imap" | "zoho" => {
            println!("Usando proveedor IMAP...");
            Box::new(ImapProvider::new()?)
        }
        _ => {
            println!("Usando proveedor Gmail...");
            Box::new(GmailProvider::new())
        }
    };

    println!("Conectando...");
    provider.conectar().await?;
    let cuenta = provider.obtener_cuenta();
    println!("Conexión OK con la cuenta: {}", cuenta);
    
    // Crear directorio para la cuenta
    let base_dir = format!("./facturas_zip/{}", cuenta);
    std::fs::create_dir_all(&base_dir)?;

    println!("Buscando correos con facturas...");
    let mensajes = provider.obtener_mensajes_ids().await?;
    println!("Mensajes encontrados: {}", mensajes.len());

    if mensajes.is_empty() {
        println!("No se encontraron mensajes.");
        return Ok(());
    }

    for message_id in mensajes {
        println!("------------------------------------");
        println!("Mensaje: {}", message_id);

        // Revisar si ya fue descargado previamente
        let mut ya_descargado = false;
        if let Ok(entries) = std::fs::read_dir(&base_dir) {
            for entry in entries.flatten() {
                let file_name = entry.file_name().to_string_lossy().to_string();
                if file_name.starts_with(&format!("{}_", message_id)) {
                    ya_descargado = true;
                    break;
                }
            }
        }

        if ya_descargado {
            println!("Mensaje {} ya descargado, omitiendo...", message_id);
            continue;
        }

        let adjuntos = match provider.descargar_zips_mensaje(&message_id).await {
            Ok(adjuntos) => adjuntos,
            Err(e) => {
                println!("Error descargando adjuntos del mensaje {}: {:?}", message_id, e);
                continue;
            }
        };

        for adjunto in adjuntos {
            println!("ZIP encontrado: {}", adjunto.nombre_archivo);
            let safe_filename = adjunto.nombre_archivo.replace("/", "_").replace("\\", "_");
            let temp_zip = format!("{}/{}_{}", base_dir, message_id, safe_filename);
            std::fs::write(&temp_zip, &adjunto.datos)?;
            println!("ZIP descargado: {}", temp_zip);

            let file = File::open(&temp_zip)?;
            let mut archive = match ZipArchive::new(file) {
                Ok(a) => a,
                Err(e) => {
                    println!("Error abriendo ZIP {}: {}", temp_zip, e);
                    continue;
                }
            };

            for i in 0..archive.len() {
                let mut zipped = archive.by_index(i)?;
                let zipped_name = zipped.name().to_string();
                println!("Archivo ZIP: {}", zipped_name);

                if zipped_name.ends_with(".xml") {
                    let mut xml = String::new();
                    zipped.read_to_string(&mut xml)?;
                    println!("XML encontrado");

                    match parser::parse_dian_xml(&xml) {
                        Ok(factura) => {
                            println!("====================================");
                            println!("Proveedor : {}", factura.proveedor);
                            println!("NIT       : {}", factura.nit);
                            println!("Factura   : {}", factura.factura);
                            println!("Fecha     : {}", factura.fecha);
                            println!("CUFE      : {}", factura.cufe);
                            println!("Total     : {}", factura.total);
                            println!("====================================");
                        }
                        Err(e) => {
                            println!("Error parseando XML: {:?}", e);
                        }
                    }
                }
            }
        }
    }

    println!("Proceso finalizado.");

    Ok(())
}
