// src/main.rs

mod gmail;
mod models;
mod oauth;
mod parser;

use anyhow::Result;
use std::fs::File;
use std::io::Read;
use zip::ZipArchive;

#[tokio::main]
async fn main() -> Result<()> {

    println!("====================================");
    println!(" Gmail Facturas DIAN");
    println!("====================================");

    // =========================
    // OAuth2 Gmail
    // =========================

    println!("Autenticando con Gmail...");

    let token = oauth::authenticate().await?;

    println!("OAuth OK");

    // =========================
    // Buscar mensajes
    // =========================

    println!("Buscando correos con facturas...");

    let mensajes = gmail::buscar_mensajes(&token).await?;

    println!("Mensajes encontrados: {}", mensajes.len());

    if mensajes.is_empty() {
        println!("No se encontraron mensajes.");
        return Ok(());
    }

    // =========================
    // Procesar mensajes
    // =========================

    for message_id in mensajes {

        println!("------------------------------------");
        println!("Mensaje: {}", message_id);

        let mensaje = gmail::descargar_mensaje(
            &token,
            &message_id,
        ).await?;

        let payload = &mensaje["payload"];

        // =========================
        // Revisar partes MIME
        // =========================

        if let Some(parts) = payload["parts"].as_array() {

            for part in parts {

                let filename = part["filename"]
                    .as_str()
                    .unwrap_or("");

                // =========================
                // Solo ZIP
                // =========================

                if filename.ends_with(".zip") {

                    println!("ZIP encontrado: {}", filename);

                    let attachment_id = part["body"]["attachmentId"]
                        .as_str()
                        .unwrap_or("");

                    if attachment_id.is_empty() {
                        continue;
                    }

                    // =========================
                    // Descargar ZIP
                    // =========================

                    let zip_bytes = gmail::descargar_adjunto(
                        &token,
                        &message_id,
                        attachment_id,
                    ).await?;

                    let temp_zip = format!("{}.zip", message_id);

                    std::fs::write(&temp_zip, &zip_bytes)?;

                    println!("ZIP descargado: {}", temp_zip);

                    // =========================
                    // Abrir ZIP
                    // =========================

                    let file = File::open(&temp_zip)?;

                    let mut archive = ZipArchive::new(file)?;

                    // =========================
                    // Recorrer archivos ZIP
                    // =========================

                    for i in 0..archive.len() {

                        let mut zipped = archive.by_index(i)?;

                        let zipped_name = zipped.name().to_string();

                        println!("Archivo ZIP: {}", zipped_name);

                        // =========================
                        // XML encontrado
                        // =========================

                        if zipped_name.ends_with(".xml") {

                            let mut xml = String::new();

                            zipped.read_to_string(&mut xml)?;

                            println!("XML encontrado");

                            // =========================
                            // Parsear XML DIAN
                            // =========================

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
        }
    }

    println!("Proceso finalizado.");

    Ok(())
}
