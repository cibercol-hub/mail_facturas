use std::fs::File;
use std::io::Read;
use zip::ZipArchive;
use roxmltree::Document;
use chrono::Local;

use crate::reporte_helpers::*;
use crate::reporte_models::{FacturaRow, DetalleRow};

pub fn procesar_zip(path: &std::path::PathBuf, zip_name: &str, serial: u32) -> Result<(FacturaRow, Vec<DetalleRow>), Box<dyn std::error::Error>> {
    let file = File::open(path)?;
    let mut archive = ZipArchive::new(file)?;
    
    let mut xml_content = String::new();
    let mut xml_filename = String::new();
    let mut pdf_filename = String::new();

    for i in 0..archive.len() {
        let mut file_in_zip = archive.by_index(i)?;
        let name = file_in_zip.name().to_string();
        if name.to_lowercase().ends_with(".xml") {
            xml_filename = name;
            file_in_zip.read_to_string(&mut xml_content)?;
        } else if name.to_lowercase().ends_with(".pdf") {
            // Usa el nombre del zip base para evitar colisiones
            pdf_filename = format!("{}.pdf", zip_name.replace(".zip", "").replace(".ZIP", ""));
            let dest_path = format!("./facturas_pdf/{}", pdf_filename);
            if let Ok(mut outfile) = std::fs::File::create(&dest_path) {
                let _ = std::io::copy(&mut file_in_zip, &mut outfile);
            }
        }
    }

    if xml_content.is_empty() {
        return Err("No se encontró archivo XML en el ZIP".into());
    }
    
    if es_xml_vacio(&xml_content) {
        let factura = FacturaRow {
            serial,
            nombre_zip: zip_name.to_string(),
            archivo_xml: xml_filename,
            archivo_pdf: pdf_filename,
            tipo_documento: "Archivo vacío".to_string(),
            numero: "N/A".to_string(),
            fecha: "N/A".to_string(),
            vendedor_nombre: "N/A".to_string(),
            vendedor_nit: "N/A".to_string(),
            vendedor_direccion: "N/A".to_string(),
            vendedor_telefono: "N/A".to_string(),
            vendedor_email: "N/A".to_string(),
            comprador_nit: "N/A".to_string(),
            subtotal: "0.00".to_string(),
            iva_porcentaje: "0%".to_string(),
            iva_valor: "0.00".to_string(),
            total: "0.00".to_string(),
            cufe_cude: "N/A".to_string(),
            estado: "XML vacío o mal formado".to_string(),
            procesado: Local::now().format("%Y-%m-%d %H:%M:%S").to_string(),
        };
        return Ok((factura, vec![]));
    }

    let doc_info = extraer_documento_from_attached_document(&xml_content);
    let (tipo_documento, contenido_documento) = if let Some((tipo, contenido)) = doc_info {
        (tipo, contenido)
    } else {
        if xml_content.contains("<Invoice") {
            ("Invoice".to_string(), xml_content.clone())
        } else if xml_content.contains("<CreditNote") {
            ("CreditNote".to_string(), xml_content.clone())
        } else {
            ("Desconocido".to_string(), xml_content.clone())
        }
    };
    
    let doc_invoice = Document::parse(&contenido_documento)?;
    let numero = obtener_texto_del_documento(&doc_invoice, "ID");
    let fecha = obtener_texto_del_documento(&doc_invoice, "IssueDate");
    let cufe_cude = obtener_texto_del_documento(&doc_invoice, "UUID");

    let mut vendedor_nombre = "N/A".to_string();
    let mut vendedor_nit = "N/A".to_string();
    let mut vendedor_direccion = "N/A".to_string();
    let mut vendedor_telefono = "N/A".to_string();
    let mut vendedor_email = "N/A".to_string();

    if let Some(node) = doc_invoice.descendants().find(|n| n.has_tag_name("AccountingSupplierParty")) {
        vendedor_nombre = obtener_nombre_completo(&node);
        vendedor_nit = obtener_nit(&node);
        vendedor_direccion = node.descendants()
            .find(|n| n.has_tag_name("AddressLine"))
            .and_then(|n| n.descendants().find(|c| c.has_tag_name("Line")))
            .and_then(|n| n.text())
            .unwrap_or("N/A")
            .to_string();
        vendedor_telefono = node.descendants()
            .find(|n| n.has_tag_name("Telephone"))
            .and_then(|n| n.text())
            .unwrap_or("N/A")
            .to_string();
        vendedor_email = node.descendants()
            .find(|n| n.has_tag_name("ElectronicMail"))
            .and_then(|n| n.text())
            .unwrap_or("N/A")
            .to_string();
    }

    if vendedor_nit == "N/A" {
        if let Ok(doc_attached) = Document::parse(&xml_content) {
            if let Some(node) = doc_attached.descendants().find(|n| n.has_tag_name("SenderParty")) {
                if let Some(tax_node) = node.descendants().find(|n| n.has_tag_name("PartyTaxScheme")) {
                    let temp_nit = obtener_nit(&tax_node);
                    if temp_nit != "N/A" {
                        vendedor_nit = temp_nit;
                        vendedor_nombre = tax_node.descendants()
                            .find(|n| n.has_tag_name("RegistrationName"))
                            .and_then(|n| n.text())
                            .unwrap_or("N/A")
                            .to_string();
                    }
                }
            }
        }
    }

    let mut comprador_nit = "N/A".to_string();
    if let Some(node) = doc_invoice.descendants().find(|n| n.has_tag_name("AccountingCustomerParty")) {
        comprador_nit = obtener_nit(&node);
    }
    if comprador_nit == "N/A" {
        if let Ok(doc_attached) = Document::parse(&xml_content) {
            if let Some(node) = doc_attached.descendants().find(|n| n.has_tag_name("ReceiverParty")) {
                if let Some(tax_node) = node.descendants().find(|n| n.has_tag_name("PartyTaxScheme")) {
                    let temp_nit = obtener_nit(&tax_node);
                    if temp_nit != "N/A" {
                        comprador_nit = temp_nit;
                    }
                }
            }
        }
    }

    let subtotal = doc_invoice.descendants()
        .find(|n| n.has_tag_name("LegalMonetaryTotal"))
        .and_then(|n| n.descendants().find(|c| c.has_tag_name("LineExtensionAmount")))
        .and_then(|n| n.text())
        .unwrap_or("0.00")
        .to_string();

    let total = doc_invoice.descendants()
        .find(|n| n.has_tag_name("LegalMonetaryTotal"))
        .and_then(|n| n.descendants().find(|c| c.has_tag_name("PayableAmount")))
        .and_then(|n| n.text())
        .unwrap_or("0.00")
        .to_string();

    let iva_valor = doc_invoice.descendants()
        .find(|n| n.has_tag_name("TaxTotal"))
        .and_then(|n| n.descendants().find(|c| c.has_tag_name("TaxAmount")))
        .and_then(|n| n.text())
        .unwrap_or("0.00")
        .to_string();

    let subtotal_num = subtotal.parse::<f64>().unwrap_or(0.0);
    let iva_num = iva_valor.parse::<f64>().unwrap_or(0.0);
    let iva_porcentaje = calcular_porcentaje_iva(subtotal_num, iva_num);

    let mut factura_original = String::new();
    if tipo_documento == "CreditNote" {
        if let Some(node) = doc_invoice.descendants()
            .find(|n| n.has_tag_name("BillingReference"))
            .and_then(|n| n.descendants().find(|c| c.has_tag_name("InvoiceDocumentReference")))
            .and_then(|n| n.descendants().find(|c| c.has_tag_name("ID")))
            .and_then(|n| n.text())
        {
            factura_original = node.to_string();
        }
    }

    let mut detalles = Vec::new();
    let line_tag = if tipo_documento == "Invoice" { "InvoiceLine" } else { "CreditNoteLine" };
    let doc_tipo_str = if tipo_documento == "Invoice" { "Factura".to_string() } else { "Nota Crédito".to_string() };
    
    for (idx, node) in doc_invoice.descendants().enumerate() {
        if node.has_tag_name(line_tag) {
            let linea = (idx + 1).to_string();
            let codigo = node.descendants()
                .find(|n| n.has_tag_name("ID"))
                .and_then(|n| n.text())
                .unwrap_or("N/A")
                .to_string();
            let descripcion = node.descendants()
                .find(|n| n.has_tag_name("Description"))
                .and_then(|n| n.text())
                .unwrap_or("N/A")
                .to_string();
            let cantidad = if tipo_documento == "Invoice" {
                node.descendants()
                    .find(|n| n.has_tag_name("InvoicedQuantity"))
                    .and_then(|n| n.text())
                    .unwrap_or("1")
                    .to_string()
            } else {
                node.descendants()
                    .find(|n| n.has_tag_name("CreditedQuantity"))
                    .and_then(|n| n.text())
                    .unwrap_or("1")
                    .to_string()
            };
            let valor_unitario = node.descendants()
                .find(|n| n.has_tag_name("PriceAmount"))
                .and_then(|n| n.text())
                .unwrap_or("0.00")
                .to_string();
            let valor_total = node.descendants()
                .find(|n| n.has_tag_name("LineExtensionAmount"))
                .and_then(|n| n.text())
                .unwrap_or("0.00")
                .to_string();
            let iva_porcentaje_linea = node.descendants()
                .find(|n| n.has_tag_name("TaxCategory"))
                .and_then(|n| n.descendants().find(|c| c.has_tag_name("Percent")))
                .and_then(|n| n.text())
                .unwrap_or("0")
                .to_string();
            let iva_valor_linea = node.descendants()
                .find(|n| n.has_tag_name("TaxTotal"))
                .and_then(|n| n.descendants().find(|c| c.has_tag_name("TaxAmount")))
                .and_then(|n| n.text())
                .unwrap_or("0.00")
                .to_string();

            detalles.push(DetalleRow {
                serial_factura: serial,
                nombre_zip: zip_name.to_string(),
                archivo_pdf: pdf_filename.clone(),
                numero_factura: numero.clone(),
                comprador_nit: comprador_nit.clone(),
                vendedor_nit: vendedor_nit.clone(),
                tipo_documento: doc_tipo_str.clone(),
                linea,
                codigo_producto: codigo,
                descripcion,
                cantidad,
                valor_unitario: formatear_numero(&valor_unitario),
                valor_total: formatear_numero(&valor_total),
                iva_porcentaje: format!("{}%", iva_porcentaje_linea),
                iva_valor: formatear_numero(&iva_valor_linea),
                factura_original: factura_original.clone(),
                nota_credito_numero: if tipo_documento == "CreditNote" { numero.clone() } else { String::new() },
            });
        }
    }

    let total_num = total.parse::<f64>().unwrap_or(0.0);
    let suma = subtotal_num + iva_num;
    let coincide = (suma - total_num).abs() < 0.01;
    let estado = if coincide { 
        format!("OK (Subtotal: ${:.2} + IVA {}: ${:.2} = Total: ${:.2})", subtotal_num, iva_porcentaje, iva_num, total_num)
    } else { 
        format!("ERROR - Subtotal+IVA (${:.2}) vs Total (${:.2}) Diferencia: ${:.2}", suma, total_num, (suma - total_num).abs())
    };

    let factura = FacturaRow {
        serial,
        nombre_zip: zip_name.to_string(),
        archivo_xml: xml_filename,
        archivo_pdf: pdf_filename,
        tipo_documento: doc_tipo_str,
        numero,
        fecha,
        vendedor_nombre,
        vendedor_nit,
        vendedor_direccion,
        vendedor_telefono,
        vendedor_email,
        comprador_nit,
        subtotal: formatear_numero(&subtotal),
        iva_porcentaje,
        iva_valor: formatear_numero(&iva_valor),
        total: formatear_numero(&total),
        cufe_cude,
        estado,
        procesado: Local::now().format("%Y-%m-%d %H:%M:%S").to_string(),
    };

    Ok((factura, detalles))
}
