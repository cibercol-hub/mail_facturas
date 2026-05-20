mod oauth;
mod google_sheets_config;
mod reporte_models;
mod reporte_helpers;
mod reporte_zip;
mod reporte_excel;
mod reporte_html;
mod reporte_sheets;

use std::collections::HashMap;
use std::env;
use std::path::Path;
use chrono::Local;
use dotenv::dotenv;
use rust_xlsxwriter::Workbook;
use crate::reporte_models::{FacturaRow, NotaCreditoRow, DetalleRow, ResumenCompradorCuatrimestre, ResumenNotaCreditoCuatrimestre};
use crate::reporte_helpers::obtener_cuatrimestre;
use crate::reporte_zip::procesar_zip;
use crate::reporte_excel::{
    escribir_hoja_compradores,
    escribir_hoja_documentos,
    escribir_hoja_resumen_compradores,
    escribir_hoja_resumen_notas_comprador,
};
use crate::reporte_html::generar_html;
use crate::google_sheets_config::load_config;
use crate::reporte_sheets::{
    get_token_info, resolve_spreadsheet_ids, upload_consolidado_google_sheets,
};

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    dotenv().ok();
    procesar_facturas().await?;
    Ok(())
}

async fn procesar_facturas() -> Result<(), Box<dyn std::error::Error>> {
    let path = Path::new("./");

    // Asegurar que exista la carpeta para PDFs
    if !Path::new("./facturas_pdf").exists() {
        std::fs::create_dir("./facturas_pdf").unwrap_or_default();
    }
    let mut serial: u32 = 1;
    let mut procesados = 0;
    let mut errores = 0;
    let mut fecha_maxima = String::new();

    let mut resumen_compradores: HashMap<(String, String, String, String), (u32, f64, f64, f64, f64)> = HashMap::new();
    let mut resumen_notas_comprador: HashMap<(String, String, String, String), (u32, f64, f64, f64, f64, Vec<String>)> = HashMap::new();

    let mut facturas_list: Vec<FacturaRow> = Vec::new();
    let mut notas_list: Vec<NotaCreditoRow> = Vec::new();
    let mut detalles_list: Vec<DetalleRow> = Vec::new();

    println!("╔════════════════════════════════════════════════════════════════════════════════╗");
    println!("║                         PROCESADOR DE FACTURAS DIAN                            ║");
    println!("╚════════════════════════════════════════════════════════════════════════════════╝");
    println!("\n📁 Buscando archivos ZIP en: ./ y recursivamente en ./facturas_zip/\n");

    let mut zip_paths = Vec::new();

    // Buscar en ./ (solo archivos directos)
    if let Ok(entries) = std::fs::read_dir("./") {
        for entry in entries.flatten() {
            if let Ok(file_type) = entry.file_type() {
                if file_type.is_file() {
                    let file_name = entry.file_name().into_string().unwrap_or_default();
                    if file_name.to_lowercase().ends_with(".zip") {
                        zip_paths.push((entry.path(), file_name));
                    }
                }
            }
        }
    }

    // Buscar recursivamente en ./facturas_zip/
    if Path::new("./facturas_zip").exists() {
        for entry in walkdir::WalkDir::new("./facturas_zip").into_iter().filter_map(|e| e.ok()) {
            if entry.path().is_file() {
                let file_name = entry.file_name().to_string_lossy().to_string();
                if file_name.to_lowercase().ends_with(".zip") {
                    zip_paths.push((entry.path().to_path_buf(), file_name));
                }
            }
        }
    }

    let mut procesados_docs: std::collections::HashMap<(String, String), (usize, bool)> = std::collections::HashMap::new();

    for (path, file_name) in zip_paths {
        match procesar_zip(&path, &file_name, serial) {
            Ok((factura, detalles)) => {
                    if let Some((ano, cuatrimestre, _)) = obtener_cuatrimestre(&factura.fecha) {
                        use chrono::Datelike;
                        let now = chrono::Local::now();
                        let current_year = now.year() as i32;
                        let current_month = now.month();
                        let current_c = match current_month { 1..=4 => 1, 5..=8 => 2, _ => 3 };
                        let current_abs = current_year * 3 + current_c - 1;
                        let inv_c = cuatrimestre.replace("Cuatrimestre ", "").parse::<i32>().unwrap_or(0);
                        let inv_abs = ano * 3 + inv_c - 1;
                        
                        if current_abs - inv_abs > 1 || inv_abs > current_abs {
                            continue;
                        }
                    } else if factura.fecha != "N/A" {
                        continue;
                    }

                    if factura.fecha != "N/A" && factura.fecha > fecha_maxima {
                        fecha_maxima = factura.fecha.clone();
                    }

                    if factura.numero != "N/A" {
                        let doc_key = (factura.vendedor_nit.clone(), factura.numero.clone());
                        if let Some(&(idx, is_nota)) = procesados_docs.get(&doc_key) {
                            if is_nota {
                                notas_list[idx].nombre_zip.push_str(&format!(", {}", factura.nombre_zip));
                            } else {
                                facturas_list[idx].nombre_zip.push_str(&format!(", {}", factura.nombre_zip));
                            }
                            
                            for d in &mut detalles_list {
                                if d.vendedor_nit == factura.vendedor_nit && d.numero_factura == factura.numero {
                                    d.nombre_zip.push_str(&format!(", {}", factura.nombre_zip));
                                }
                            }
                            continue;
                        }
                    }

                    let es_nota = factura.tipo_documento == "Nota Crédito";
                    if es_nota {
                        let factura_original = detalles.first().map(|d| d.factura_original.clone()).unwrap_or_default();
                        let nota = NotaCreditoRow {
                            serial: factura.serial,
                            nombre_zip: factura.nombre_zip.clone(),
                            archivo_xml: factura.archivo_xml.clone(),
                            archivo_pdf: factura.archivo_pdf.clone(),
                            tipo_documento: factura.tipo_documento.clone(),
                            numero: factura.numero.clone(),
                            fecha: factura.fecha.clone(),
                            vendedor_nombre: factura.vendedor_nombre.clone(),
                            vendedor_nit: factura.vendedor_nit.clone(),
                            vendedor_direccion: factura.vendedor_direccion.clone(),
                            vendedor_telefono: factura.vendedor_telefono.clone(),
                            vendedor_email: factura.vendedor_email.clone(),
                            comprador_nit: factura.comprador_nit.clone(),
                            subtotal: factura.subtotal.clone(),
                            iva_porcentaje: factura.iva_porcentaje.clone(),
                            iva_valor: factura.iva_valor.clone(),
                            total: factura.total.clone(),
                            cufe_cude: factura.cufe_cude.clone(),
                            estado: factura.estado.clone(),
                            procesado: factura.procesado.clone(),
                            factura_original,
                        };
                        let idx = notas_list.len();
                        notas_list.push(nota);
                        if factura.numero != "N/A" {
                            procesados_docs.insert((factura.vendedor_nit.clone(), factura.numero.clone()), (idx, true));
                        }
                    } else {
                        let idx = facturas_list.len();
                        facturas_list.push(factura.clone());
                        if factura.numero != "N/A" {
                            procesados_docs.insert((factura.vendedor_nit.clone(), factura.numero.clone()), (idx, false));
                        }
                    }

                    for d in &detalles {
                        detalles_list.push(d.clone());
                    }

                    if factura.tipo_documento != "Archivo vacío" && factura.total != "0.00" {
                        if let Some((ano, cuatrimestre, periodo)) = obtener_cuatrimestre(&factura.fecha) {
                            let total_num = factura.total.parse::<f64>().unwrap_or(0.0);
                            let subtotal_num = factura.subtotal.parse::<f64>().unwrap_or(0.0);
                            let iva_num = factura.iva_valor.parse::<f64>().unwrap_or(0.0);
                            let (iva_19, iva_5) = if factura.iva_porcentaje == "19%" {
                                (iva_num, 0.0)
                            } else if factura.iva_porcentaje == "5%" {
                                (0.0, iva_num)
                            } else {
                                (0.0, 0.0)
                            };

                            let key_comp = (
                                factura.comprador_nit.clone(),
                                ano.to_string(),
                                cuatrimestre.clone(),
                                periodo.clone(),
                            );
                            if es_nota {
                                let entry = resumen_notas_comprador
                                    .entry(key_comp)
                                    .or_insert((0, 0.0, 0.0, 0.0, 0.0, Vec::new()));
                                entry.0 += 1;
                                entry.1 += subtotal_num;
                                entry.2 += iva_19;
                                entry.3 += iva_5;
                                entry.4 += total_num;
                                if let Some(det) = detalles.first() {
                                    if !det.factura_original.is_empty() {
                                        entry.5.push(det.factura_original.clone());
                                    }
                                }
                            } else {
                                let entry = resumen_compradores.entry(key_comp).or_insert((0, 0.0, 0.0, 0.0, 0.0));
                                entry.0 += 1;
                                entry.1 += subtotal_num;
                                entry.2 += iva_19;
                                entry.3 += iva_5;
                                entry.4 += total_num;
                            }
                        }
                    }

                    println!("✅ [{}] {}", serial, file_name);
                    println!("   📄 {}: {} | Fecha: {}", factura.tipo_documento, factura.numero, factura.fecha);
                    println!("   🏢 Vendedor: {} (NIT: {})", factura.vendedor_nombre, factura.vendedor_nit);
                    println!("   🏪 Comprador NIT: {}", factura.comprador_nit);
                    println!("   💰 Subtotal: ${:.2} | IVA {}: ${:.2} | Total: ${:.2}\n",
                        factura.subtotal.parse::<f64>().unwrap_or(0.0),
                        factura.iva_porcentaje,
                        factura.iva_valor.parse::<f64>().unwrap_or(0.0),
                        factura.total.parse::<f64>().unwrap_or(0.0)
                    );
                    procesados += 1;
                    serial += 1;
                }
                Err(e) => {
                    println!("❌ {} - Error: {}", file_name, e);
                    errores += 1;
                }
            }
        }

    let mut resumen_compradores_vec = Vec::new();
    for ((comprador_nit, ano, cuatrimestre, periodo), (total_facturas, total_subtotal, total_iva_19, total_iva_5, total_general)) in resumen_compradores {
        let total_iva_general = total_iva_19 + total_iva_5;
        resumen_compradores_vec.push(ResumenCompradorCuatrimestre {
            comprador_nit,
            ano,
            cuatrimestre,
            periodo,
            total_facturas,
            total_subtotal: format!("{:.2}", total_subtotal),
            total_iva_19: format!("{:.2}", total_iva_19),
            total_iva_5: format!("{:.2}", total_iva_5),
            total_iva_general: format!("{:.2}", total_iva_general),
            total_general: format!("{:.2}", total_general),
        });
    }
    resumen_compradores_vec.sort_by(|a, b| {
        a.comprador_nit
            .cmp(&b.comprador_nit)
            .then(a.ano.cmp(&b.ano))
            .then(a.cuatrimestre.cmp(&b.cuatrimestre))
    });

    let mut resumen_notas_vec = Vec::new();
    for ((comprador_nit, ano, cuatrimestre, periodo), (total_notas, total_subtotal, total_iva_19, total_iva_5, total_general, facturas_orig)) in resumen_notas_comprador {
        let total_iva_general = total_iva_19 + total_iva_5;
        let facturas_unicas: Vec<String> = facturas_orig.into_iter().collect::<std::collections::HashSet<_>>().into_iter().collect();
        let facturas_str = facturas_unicas.join(", ");
        resumen_notas_vec.push(ResumenNotaCreditoCuatrimestre {
            comprador_nit,
            ano,
            cuatrimestre,
            periodo,
            total_notas,
            total_subtotal: format!("{:.2}", total_subtotal),
            total_iva_19: format!("{:.2}", total_iva_19),
            total_iva_5: format!("{:.2}", total_iva_5),
            total_iva_general: format!("{:.2}", total_iva_general),
            total_general: format!("{:.2}", total_general),
            facturas_asociadas: if facturas_str.is_empty() { "No especificadas".to_string() } else { facturas_str },
        });
    }
    resumen_notas_vec.sort_by(|a, b| {
        a.comprador_nit
            .cmp(&b.comprador_nit)
            .then(a.ano.cmp(&b.ano))
            .then(a.cuatrimestre.cmp(&b.cuatrimestre))
    });

    let mut workbook = Workbook::new();
    escribir_hoja_resumen_compradores(&mut workbook, &resumen_compradores_vec)?;
    escribir_hoja_resumen_notas_comprador(&mut workbook, &resumen_notas_vec)?;

    if !facturas_list.is_empty() {
        let headers = vec![
            "Serial", "ZIP", "XML", "Tipo", "Número", "Fecha",
            "Vendedor", "NIT Vendedor", "Dirección", "Teléfono", "Email",
            "NIT Comprador", "Subtotal", "IVA %", "IVA $", "Total", "CUFE/CUDE", "Estado", "Procesado"
        ];
        let mut rows = Vec::new();
        for f in &facturas_list {
            rows.push(vec![
                f.serial.to_string(), f.nombre_zip.clone(), f.archivo_xml.clone(), f.tipo_documento.clone(),
                f.numero.clone(), f.fecha.clone(), f.vendedor_nombre.clone(), f.vendedor_nit.clone(),
                f.vendedor_direccion.clone(), f.vendedor_telefono.clone(), f.vendedor_email.clone(),
                f.comprador_nit.clone(), f.subtotal.clone(), f.iva_porcentaje.clone(), f.iva_valor.clone(),
                f.total.clone(), f.cufe_cude.clone(), f.estado.clone(), f.procesado.clone()
            ]);
        }
        escribir_hoja_documentos(&mut workbook, "Facturas", headers, rows)?;
    }

    if !notas_list.is_empty() {
        let headers = vec![
            "Serial", "ZIP", "XML", "Tipo", "Número", "Fecha",
            "Vendedor", "NIT Vendedor", "Dirección", "Teléfono", "Email",
            "NIT Comprador", "Subtotal", "IVA %", "IVA $", "Total", "CUFE/CUDE", "Estado", "Procesado", "Factura Original"
        ];
        let mut rows = Vec::new();
        for n in &notas_list {
            rows.push(vec![
                n.serial.to_string(), n.nombre_zip.clone(), n.archivo_xml.clone(), n.tipo_documento.clone(),
                n.numero.clone(), n.fecha.clone(), n.vendedor_nombre.clone(), n.vendedor_nit.clone(),
                n.vendedor_direccion.clone(), n.vendedor_telefono.clone(), n.vendedor_email.clone(),
                n.comprador_nit.clone(), n.subtotal.clone(), n.iva_porcentaje.clone(), n.iva_valor.clone(),
                n.total.clone(), n.cufe_cude.clone(), n.estado.clone(), n.procesado.clone(),
                n.factura_original.clone()
            ]);
        }
        escribir_hoja_documentos(&mut workbook, "NotasCredito", headers, rows)?;
    }

    if !facturas_list.is_empty() || !notas_list.is_empty() {
        escribir_hoja_compradores(&mut workbook, &facturas_list, &notas_list)?;
    }

    if !detalles_list.is_empty() {
        let headers = vec![
            "Serial Factura", "ZIP", "Nº Documento", "NIT Comprador", "NIT Vendedor", "Tipo Documento",
            "Línea", "Código Producto", "Descripción", "Cantidad",
            "Valor Unitario", "Valor Total", "IVA %", "IVA $", "Factura Original (solo NC)", "Nota Crédito N°"
        ];
        let mut rows = Vec::new();
        for d in &detalles_list {
            rows.push(vec![
                d.serial_factura.to_string(), d.nombre_zip.clone(), d.numero_factura.clone(),
                d.comprador_nit.clone(), d.vendedor_nit.clone(), d.tipo_documento.clone(),
                d.linea.clone(), d.codigo_producto.clone(), d.descripcion.clone(), d.cantidad.clone(),
                d.valor_unitario.clone(), d.valor_total.clone(), d.iva_porcentaje.clone(), d.iva_valor.clone(),
                d.factura_original.clone(), d.nota_credito_numero.clone()
            ]);
        }
        escribir_hoja_documentos(&mut workbook, "Detalle", headers, rows)?;
    }

    let reporte_fecha = if fecha_maxima.is_empty() {
        Local::now().format("%Y%m%d").to_string()
    } else {
        fecha_maxima.replace("-", "")
    };
    let archivo_excel = format!("reporte_facturas_{}.xlsx", reporte_fecha);
    workbook.save(&archivo_excel)?;

    let html_file = generar_html(
        &facturas_list,
        &notas_list,
        &detalles_list,
        &resumen_compradores_vec,
        &resumen_notas_vec,
        &reporte_fecha,
    )?;

    let skip_sheets = env::var("GOOGLE_SHEETS_SKIP")
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false);

    if skip_sheets {
        println!("⏭️ GOOGLE_SHEETS_SKIP activo; no se suben datos a Google Sheets.");
    } else {
        println!("🔗 Autenticando con Google Sheets...");
        let token =
            oauth::authenticate_scopes(&["https://www.googleapis.com/auth/spreadsheets"]).await?;
        match get_token_info(&token).await {
            Ok(info) => {
                if let Some(email) = info["email"].as_str() {
                    println!("🔑 Cuenta autenticada: {}", email);
                } else if let Some(sub) = info["sub"].as_str() {
                    println!("🔑 Token válido para usuario sub: {}", sub);
                } else {
                    println!("🔑 Token válido. Scopes: {}", info["scope"].as_str().unwrap_or("n/a"));
                }
            }
            Err(e) => println!("⚠️ No se pudo obtener info del token: {}", e),
        }

        let mut sheets_config = load_config();
        let env_consolidado = env::var("GOOGLE_SHEET_CONSOLIDADO_ID").ok();

        match resolve_spreadsheet_ids(
            &token,
            &reporte_fecha,
            env_consolidado,
            &mut sheets_config,
        )
        .await
        {
            Ok(Some(consolidado_id)) => {

                println!(
                    "🔗 Subiendo hoja consolidada a Google Sheets {}...",
                    consolidado_id
                );
                match upload_consolidado_google_sheets(
                    &token,
                    &consolidado_id,
                    &facturas_list,
                    &notas_list,
                    &detalles_list,
                    &resumen_compradores_vec,
                    &resumen_notas_vec,
                    &reporte_fecha,
                )
                .await
                {
                    Ok(_) => {
                        println!(
                            "✅ Consolidado: {}",
                            google_sheets_config::spreadsheet_url(&consolidado_id)
                        );
                    }
                    Err(e) => println!("⚠️ Error cargando hoja consolidada: {}", e),
                }
            }
            Ok(_) => println!("⚠️ No se obtuvieron IDs de Google Sheets."),
            Err(e) => println!("⚠️ Error preparando Google Sheets: {}", e),
        }
    }

    println!("╔════════════════════════════════════════════════════════════════════════════════╗");
    println!("║                             RESUMEN DE PROCESO                                 ║");
    println!("╚════════════════════════════════════════════════════════════════════════════════╝");
    println!("✅ Archivos procesados: {}", procesados);
    println!("❌ Errores: {}", errores);
    println!("📊 Archivo Excel generado: {}", archivo_excel);
    println!("🌐 Archivo HTML interactivo generado: {}", html_file);
    println!("   - Jerarquía: Comprador → Vendedor → Documento → Detalle de líneas.");
    println!("   - Los ítems devueltos (notas crédito y líneas de factura anuladas) aparecen tachados.");

    if !resumen_compradores_vec.is_empty() {
        println!("\n╔════════════════════════════════════════════════════════════════════════════════╗");
        println!("║                    RESUMEN DE FACTURAS POR COMPRADOR Y CUATRIMESTRE            ║");
        println!("╚════════════════════════════════════════════════════════════════════════════════╝");
        let mut current = String::new();
        for row in &resumen_compradores_vec {
            if current != row.comprador_nit {
                if !current.is_empty() { println!(); }
                println!("🏪 Comprador NIT: {}", row.comprador_nit);
                current = row.comprador_nit.clone();
            }
            println!("   📅 {} - {}: {} facturas | Total: ${} (Subtotal: ${} | IVA 19%: ${} | IVA 5%: ${} | Total IVA: ${})", 
                row.ano, row.periodo, row.total_facturas, row.total_general, 
                row.total_subtotal, row.total_iva_19, row.total_iva_5, row.total_iva_general);
        }
    }

    if !resumen_notas_vec.is_empty() {
        println!("\n╔════════════════════════════════════════════════════════════════════════════════╗");
        println!("║                RESUMEN DE NOTAS CRÉDITO POR COMPRADOR Y CUATRIMESTRE           ║");
        println!("╚════════════════════════════════════════════════════════════════════════════════╝");
        let mut current = String::new();
        for row in &resumen_notas_vec {
            if current != row.comprador_nit {
                if !current.is_empty() { println!(); }
                println!("🏪 Comprador NIT: {}", row.comprador_nit);
                current = row.comprador_nit.clone();
            }
            println!("   📅 {} - {}: {} notas crédito | Total: ${} (Subtotal: ${} | IVA 19%: ${} | IVA 5%: ${} | Total IVA: ${}) | Facturas anuladas: {}", 
                row.ano, row.periodo, row.total_notas, row.total_general, 
                row.total_subtotal, row.total_iva_19, row.total_iva_5, row.total_iva_general, row.facturas_asociadas);
        }
    }

    println!("\n✨ Proceso completado exitosamente!");
    Ok(())
}
