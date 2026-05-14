use std::fs::File;
use std::io::Read;
use std::path::Path;
use zip::ZipArchive;
use roxmltree::Document;
use csv::Writer;
use serde::Serialize;

#[derive(Serialize)]
struct FacturaRow {
    serial: u32,
    archivo: String,
    numero: String,
    fecha: String,
    proveedor: String,
    total: String,
}

#[derive(Serialize)]
struct DetalleRow {
    serial_factura: u32,
    numero_factura: String,
    codigo_producto: String,
    descripcion: String,
    valor_producto: String,
    cantidad: String,
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    procesar_facturas()?;
    Ok(())
}

fn procesar_facturas() -> Result<(), Box<dyn std::error::Error>> {
    let mut wtr = Writer::from_path("reporte_facturas.csv")?;
    let mut wtr_detalle = Writer::from_path("reporte_detalle_facturas.csv")?;
    let path = Path::new("./");
    let mut serial: u32 = 1;

    println!("Procesando archivos ZIP existentes...\n");

    for entry in std::fs::read_dir(path)? {
        let entry = entry?;
        let file_name = entry.file_name().into_string().unwrap();

        if file_name.ends_with(".zip") {
            match procesar_zip(&entry.path(), &file_name, serial) {
                Ok((datos, detalles)) => {
                    wtr.serialize(&datos)?;
                    
                    let total_detalle: f64 = detalles.iter()
                        .map(|d| d.valor_producto.parse::<f64>().unwrap_or(0.0))
                        .sum();
                    
                    let total_factura = datos.total.parse::<f64>().unwrap_or(0.0);
                    let coincide = (total_detalle - total_factura).abs() < 0.01;
                    let estado = if coincide { "✅" } else { "⚠️" };
                    
                    for detalle in &detalles {
                        wtr_detalle.serialize(detalle)?;
                    }
                    
                    println!("{} [{}] Factura: {} | Fecha: {} | Total: ${} | Items: {}", 
                        estado,
                        serial,
                        datos.numero,
                        datos.fecha,
                        datos.total,
                        detalles.len()
                    );
                    
                    serial += 1;
                }
                Err(e) => println!("❌ {} - Error: {}", file_name, e),
            }
        }
    }

    wtr.flush()?;
    wtr_detalle.flush()?;
    println!("\n✨ Reportes guardados:");
    println!("  - reporte_facturas.csv");
    println!("  - reporte_detalle_facturas.csv");
    Ok(())
}

fn procesar_zip(path: &std::path::PathBuf, file_name: &str, serial: u32) -> Result<(FacturaRow, Vec<DetalleRow>), Box<dyn std::error::Error>> {
    let file = File::open(path)?;
    let mut archive = ZipArchive::new(file)?;
    
    let mut xml_content = String::new();

    for i in 0..archive.len() {
        let mut file_in_zip = archive.by_index(i)?;
        if file_in_zip.name().ends_with(".xml") {
            file_in_zip.read_to_string(&mut xml_content)?;
            break;
        }
    }

    let doc = Document::parse(&xml_content)?;

    // Buscar el Invoice embebido en CDATA
    let invoice_xml = doc.descendants()
        .find(|n| n.has_tag_name("Description"))
        .and_then(|n| n.text())
        .unwrap_or("");

    // Si no encontramos Invoice en CDATA, usar el documento completo
    let doc_invoice = if invoice_xml.contains("<Invoice") {
        Document::parse(invoice_xml)?
    } else {
        doc.clone()
    };

    // Extraer número de factura
    let numero = doc_invoice.descendants()
        .find(|n| n.has_tag_name("ID"))
        .and_then(|n| n.text())
        .unwrap_or("N/A")
        .to_string();

    // Extraer fecha
    let fecha = doc_invoice.descendants()
        .find(|n| n.has_tag_name("IssueDate"))
        .and_then(|n| n.text())
        .unwrap_or("N/A")
        .to_string();

    // Extraer proveedor
    let proveedor = doc_invoice.descendants()
        .find(|n| n.has_tag_name("RegistrationName"))
        .and_then(|n| n.text())
        .unwrap_or("N/A")
        .to_string();

    // Extraer total (PayableAmount)
    let total = doc_invoice.descendants()
        .find(|n| n.has_tag_name("PayableAmount"))
        .and_then(|n| n.text())
        .unwrap_or("0.00")
        .to_string();

    let factura = FacturaRow {
        serial,
        archivo: file_name.to_string(),
        numero: numero.clone(),
        fecha,
        proveedor,
        total,
    };

    // Extraer detalles de líneas de factura
    let mut detalles = Vec::new();
    
    for node in doc_invoice.descendants() {
        if node.has_tag_name("InvoiceLine") {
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

            let valor = node.descendants()
                .find(|n| n.has_tag_name("LineExtensionAmount"))
                .and_then(|n| n.text())
                .unwrap_or("0.00")
                .to_string();

            let cantidad = node.descendants()
                .find(|n| n.has_tag_name("InvoicedQuantity"))
                .and_then(|n| n.text())
                .unwrap_or("1")
                .to_string();

            detalles.push(DetalleRow {
                serial_factura: serial,
                numero_factura: numero.clone(),
                codigo_producto: codigo,
                descripcion,
                valor_producto: valor,
                cantidad,
            });
        }
    }

    Ok((factura, detalles))
}