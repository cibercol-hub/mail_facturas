use std::collections::HashMap;
use reqwest::Client;
use serde_json::json;
use urlencoding::encode;
use crate::google_sheets_config::{self, GoogleSheetsConfig};
use crate::reporte_helpers::obtener_cuatrimestre;
use crate::reporte_models::{FacturaRow, NotaCreditoRow, DetalleRow, ResumenCompradorCuatrimestre, ResumenNotaCreditoCuatrimestre};

pub async fn create_spreadsheet(
    client: &Client,
    token: &str,
    title: &str,
    initial_sheet_title: &str,
) -> Result<String, Box<dyn std::error::Error>> {
    let url = "https://sheets.googleapis.com/v4/spreadsheets";
    let response = client
        .post(url)
        .bearer_auth(token)
        .json(&json!({
            "properties": { "title": title },
            "sheets": [{
                "properties": { "title": initial_sheet_title }
            }]
        }))
        .send()
        .await?;
    let status = response.status();
    let body: serde_json::Value = response.json().await?;
    if !status.is_success() {
        return Err(format!("create_spreadsheet failed: {} - {}", status, body).into());
    }
    body["spreadsheetId"]
        .as_str()
        .map(|s| s.to_string())
        .ok_or_else(|| format!("create_spreadsheet: respuesta sin spreadsheetId: {}", body).into())
}

/// Resuelve IDs: variable de entorno > google_sheets.json > crear por API.
pub async fn resolve_spreadsheet_ids(
    token: &str,
    reporte_fecha: &str,
    env_reporte: Option<String>,
    env_consolidado: Option<String>,
    config: &mut GoogleSheetsConfig,
) -> Result<(Option<String>, Option<String>), Box<dyn std::error::Error>> {
    let client = Client::new();
    let mut reporte_id = env_reporte.or_else(|| config.spreadsheet_id.clone());
    let mut consolidado_id = env_consolidado.or_else(|| config.consolidado_spreadsheet_id.clone());
    let mut config_changed = false;

    if reporte_id.is_none() {
        let title = format!("reporte_facturas_{}", reporte_fecha);
        let id = create_spreadsheet(&client, token, &title, "Facturas").await?;
        println!(
            "📄 Google Sheet de reporte creado: {}",
            google_sheets_config::spreadsheet_url(&id)
        );
        reporte_id = Some(id.clone());
        config.spreadsheet_id = Some(id);
        config_changed = true;
    }

    if consolidado_id.is_none() {
        let title = format!("consolidado_facturas_{}", reporte_fecha);
        let id = create_spreadsheet(&client, token, &title, "Datos").await?;
        println!(
            "📄 Google Sheet consolidado creado: {}",
            google_sheets_config::spreadsheet_url(&id)
        );
        consolidado_id = Some(id.clone());
        config.consolidado_spreadsheet_id = Some(id);
        config_changed = true;
    }

    if config_changed {
        google_sheets_config::save_config(config)?;
        println!(
            "💾 IDs guardados en {} (las próximas ejecuciones los reutilizarán)",
            google_sheets_config::CONFIG_FILENAME
        );
        println!(
            "   También puedes fijarlos con GOOGLE_SHEET_ID y GOOGLE_SHEET_CONSOLIDADO_ID"
        );
    }

    Ok((reporte_id, consolidado_id))
}

struct DocumentoMeta {
    fecha: String,
    vendedor_nombre: String,
    subtotal: String,
    iva_valor: String,
    total: String,
    numero: String,
    es_nota_credito: bool,
}

fn tipo_documento_etiqueta(es_nota_credito: bool) -> &'static str {
    if es_nota_credito {
        "nota credito"
    } else {
        "factura"
    }
}

fn cuatrimestre_desde_fecha(fecha: &str) -> String {
    obtener_cuatrimestre(fecha)
        .map(|(ano, cuatrimestre, _)| {
            let num = cuatrimestre
                .chars()
                .filter(|c| c.is_ascii_digit())
                .collect::<String>();
            if num.is_empty() {
                format!("{} {}", ano, cuatrimestre)
            } else {
                format!("{}-{}", ano, num)
            }
        })
        .unwrap_or_default()
}

fn suma_detalle_linea(base: &str, iva: &str) -> String {
    let base_n = base.parse::<f64>().unwrap_or(0.0);
    let iva_n = iva.parse::<f64>().unwrap_or(0.0);
    format!("{:.2}", base_n + iva_n)
}

pub fn build_consolidado_rows(
    facturas: &[FacturaRow],
    notas: &[NotaCreditoRow],
    detalles: &[DetalleRow],
) -> Vec<Vec<String>> {
    let mut por_serial: HashMap<u32, DocumentoMeta> = HashMap::new();

    for f in facturas {
        por_serial.insert(
            f.serial,
            DocumentoMeta {
                fecha: f.fecha.clone(),
                vendedor_nombre: f.vendedor_nombre.clone(),
                subtotal: f.subtotal.clone(),
                iva_valor: f.iva_valor.clone(),
                total: f.total.clone(),
                numero: f.numero.clone(),
                es_nota_credito: false,
            },
        );
    }
    for n in notas {
        por_serial.insert(
            n.serial,
            DocumentoMeta {
                fecha: n.fecha.clone(),
                vendedor_nombre: n.vendedor_nombre.clone(),
                subtotal: n.subtotal.clone(),
                iva_valor: n.iva_valor.clone(),
                total: n.total.clone(),
                numero: n.numero.clone(),
                es_nota_credito: true,
            },
        );
    }

    let mut rows = vec![vec![
        "cuatrimestre".to_string(),
        "nit_comprador".to_string(),
        "nit_vendedor".to_string(),
        "nombre_vendedor".to_string(),
        "total_base".to_string(),
        "total_iva".to_string(),
        "total".to_string(),
        "tipo".to_string(),
        "id".to_string(),
        "concepto".to_string(),
        "valor_base_detalle".to_string(),
        "valor_base_detalle_iva".to_string(),
        "valor_base_total".to_string(),
    ]];

    let mut data_rows: Vec<Vec<String>> = Vec::new();
    for d in detalles {
        let Some(meta) = por_serial.get(&d.serial_factura) else {
            continue;
        };
        let es_nota = d.tipo_documento.contains("Nota") || meta.es_nota_credito;
        let id = if es_nota && !d.nota_credito_numero.is_empty() {
            d.nota_credito_numero.clone()
        } else {
            meta.numero.clone()
        };

        data_rows.push(vec![
            cuatrimestre_desde_fecha(&meta.fecha),
            d.comprador_nit.clone(),
            d.vendedor_nit.clone(),
            meta.vendedor_nombre.clone(),
            meta.subtotal.clone(),
            meta.iva_valor.clone(),
            meta.total.clone(),
            tipo_documento_etiqueta(es_nota).to_string(),
            id,
            d.descripcion.clone(),
            d.valor_total.clone(),
            d.iva_valor.clone(),
            suma_detalle_linea(&d.valor_total, &d.iva_valor),
        ]);
    }

    data_rows.sort_by(|a, b| {
        a[0].cmp(&b[0])
            .then(a[1].cmp(&b[1]))
            .then(a[2].cmp(&b[2]))
            .then(a[7].cmp(&b[7]))
            .then(a[8].cmp(&b[8]))
            .then(a[9].cmp(&b[9]))
    });
    rows.extend(data_rows);
    rows
}

async fn ensure_consolidado_sheet(
    client: &Client,
    spreadsheet_id: &str,
    token: &str,
    sheet_name: &str,
) -> Result<(), Box<dyn std::error::Error>> {
    let existing = get_sheets_info(client, spreadsheet_id, token).await?;
    if existing.contains_key(sheet_name) {
        return Ok(());
    }
    if existing.len() == 1 {
        let (&current_title, &sheet_id) = existing.iter().next().unwrap();
        if current_title != sheet_name {
            let url = format!(
                "https://sheets.googleapis.com/v4/spreadsheets/{}:batchUpdate",
                spreadsheet_id
            );
            client
                .post(&url)
                .bearer_auth(token)
                .json(&json!({
                    "requests": [{
                        "updateSheetProperties": {
                            "properties": {
                                "sheetId": sheet_id,
                                "title": sheet_name
                            },
                            "fields": "title"
                        }
                    }]
                }))
                .send()
                .await?
                .error_for_status()?;
        }
        return Ok(());
    }
    create_missing_sheets(client, spreadsheet_id, token, &[sheet_name]).await
}

pub async fn upload_consolidado_google_sheets(
    token: &str,
    spreadsheet_id: &str,
    facturas: &[FacturaRow],
    notas: &[NotaCreditoRow],
    detalles: &[DetalleRow],
    reporte_fecha: &str,
) -> Result<(), Box<dyn std::error::Error>> {
    let client = Client::new();
    let sheet_name = "Datos";
    let spreadsheet_title = format!("consolidado_facturas_{}", reporte_fecha);

    rename_spreadsheet(&client, spreadsheet_id, token, &spreadsheet_title).await?;
    ensure_consolidado_sheet(&client, spreadsheet_id, token, sheet_name).await?;
    clear_sheet(&client, spreadsheet_id, token, sheet_name).await?;

    let rows = build_consolidado_rows(facturas, notas, detalles);
    write_sheet_values(&client, spreadsheet_id, token, sheet_name, &rows).await?;
    Ok(())
}

pub async fn get_token_info(token: &str) -> Result<serde_json::Value, Box<dyn std::error::Error>> {
    let client = Client::new();
    let response = client
        .get("https://oauth2.googleapis.com/tokeninfo")
        .query(&[("access_token", token)])
        .send()
        .await?
        .error_for_status()?;

    let body: serde_json::Value = response.json().await?;
    Ok(body)
}

pub async fn get_spreadsheet_locale(client: &Client, spreadsheet_id: &str, token: &str) -> Result<String, Box<dyn std::error::Error>> {
    let url = format!("https://sheets.googleapis.com/v4/spreadsheets/{}?fields=properties.locale", spreadsheet_id);
    let response = client
        .get(&url)
        .bearer_auth(token)
        .send()
        .await?
        .error_for_status()?;

    let body: serde_json::Value = response.json().await?;
    let locale = body["properties"]["locale"].as_str().unwrap_or("en_US").to_string();
    Ok(locale)
}

pub fn get_formula_separator(locale: &str) -> &'static str {
    if locale.starts_with("es_") || locale.starts_with("es-") || 
       locale.starts_with("de_") || locale.starts_with("de-") ||
       locale.starts_with("fr_") || locale.starts_with("fr-") ||
       locale.starts_with("it_") || locale.starts_with("it-") ||
       locale.starts_with("pt_") || locale.starts_with("pt-") ||
       locale.starts_with("nl_") || locale.starts_with("nl-") ||
       locale.starts_with("ru_") || locale.starts_with("ru-") ||
       locale.starts_with("tr_") || locale.starts_with("tr-") ||
       locale.starts_with("pl_") || locale.starts_with("pl-") ||
       locale.starts_with("ja_") || locale.starts_with("ja-") {
        ";"
    } else {
        ","
    }
}

pub async fn get_sheets_info(client: &Client, spreadsheet_id: &str, token: &str) -> Result<std::collections::HashMap<String, i64>, Box<dyn std::error::Error>> {
    let url = format!("https://sheets.googleapis.com/v4/spreadsheets/{}?fields=sheets.properties.title,sheets.properties.sheetId", spreadsheet_id);
    let response = client
        .get(&url)
        .bearer_auth(token)
        .send()
        .await?
        .error_for_status()?;

    let body: serde_json::Value = response.json().await?;
    let mut sheets_map = std::collections::HashMap::new();

    if let Some(sheets) = body["sheets"].as_array() {
        for sheet in sheets {
            if let Some(title) = sheet["properties"]["title"].as_str() {
                if let Some(id) = sheet["properties"]["sheetId"].as_i64() {
                    sheets_map.insert(title.to_string(), id);
                }
            }
        }
    }
    Ok(sheets_map)
}

pub async fn rename_spreadsheet(client: &Client, spreadsheet_id: &str, token: &str, new_title: &str) -> Result<(), Box<dyn std::error::Error>> {
    let url = format!("https://sheets.googleapis.com/v4/spreadsheets/{}:batchUpdate", spreadsheet_id);
    let request_body = json!({
        "requests": [
            {
                "updateSpreadsheetProperties": {
                    "properties": {
                        "title": new_title
                    },
                    "fields": "title"
                }
            }
        ]
    });
    
    client.post(&url)
        .bearer_auth(token)
        .json(&request_body)
        .send()
        .await?
        .error_for_status()?;
    
    Ok(())
}

pub async fn create_missing_sheets(client: &Client, spreadsheet_id: &str, token: &str, sheet_names: &[&str]) -> Result<(), Box<dyn std::error::Error>> {
    let existing = get_sheets_info(client, spreadsheet_id, token).await?;
    let mut requests = Vec::new();

    for sheet_name in sheet_names {
        if !existing.contains_key(*sheet_name) {
            requests.push(json!({
                "addSheet": {
                    "properties": { "title": sheet_name }
                }
            }));
        }
    }

    if requests.is_empty() {
        return Ok(());
    }

    let url = format!("https://sheets.googleapis.com/v4/spreadsheets/{}:batchUpdate", spreadsheet_id);
    let response = client
        .post(&url)
        .bearer_auth(token)
        .json(&json!({ "requests": requests }))
        .send()
        .await?;
    let status = response.status();
    let body = response.text().await?;
    if !status.is_success() {
        return Err(format!("create_missing_sheets batchUpdate failed: {} - {}", status, body).into());
    }
    Ok(())
}

pub async fn clear_sheet(client: &Client, spreadsheet_id: &str, token: &str, sheet_name: &str) -> Result<(), Box<dyn std::error::Error>> {
    let encoded_range = encode(sheet_name);
    let url = format!("https://sheets.googleapis.com/v4/spreadsheets/{}/values/{}:clear", spreadsheet_id, encoded_range);
    client
        .post(&url)
        .bearer_auth(token)
        .json(&json!({}))
        .send()
        .await?
        .error_for_status()?;
    Ok(())
}

pub async fn set_data_validation(
    client: &Client,
    spreadsheet_id: &str,
    token: &str,
    sheet_id: i64,
    start_row: u32,
    end_row: u32,
    start_col: u32,
    end_col: u32,
    formula_range: &str,
) -> Result<(), Box<dyn std::error::Error>> {
    let url = format!("https://sheets.googleapis.com/v4/spreadsheets/{}:batchUpdate", spreadsheet_id);
    let formula_value = if formula_range.starts_with('=') {
        formula_range.to_string()
    } else {
        format!("={}", formula_range)
    };
    let response = client
        .post(&url)
        .bearer_auth(token)
        .json(&json!({
            "requests": [{
                "setDataValidation": {
                    "range": {
                        "sheetId": sheet_id,
                        "startRowIndex": start_row,
                        "endRowIndex": end_row,
                        "startColumnIndex": start_col,
                        "endColumnIndex": end_col
                    },
                    "rule": {
                        "condition": {
                            "type": "ONE_OF_RANGE",
                            "values": [{ "userEnteredValue": formula_value }]
                        },
                        "showCustomUi": true,
                        "strict": false
                    }
                }
            }]
        }))
        .send()
        .await?;
    let status = response.status();
    let body = response.text().await?;
    if !status.is_success() {
        return Err(format!("set_data_validation batchUpdate failed: {} - {}", status, body).into());
    }
    Ok(())
}

pub async fn write_sheet_values(
    client: &Client,
    spreadsheet_id: &str,
    token: &str,
    sheet_name: &str,
    rows: &[Vec<String>],
) -> Result<(), Box<dyn std::error::Error>> {
    let range = format!("{}!A1", sheet_name);
    let url = format!("https://sheets.googleapis.com/v4/spreadsheets/{}/values:batchUpdate", spreadsheet_id);
    client
        .post(&url)
        .bearer_auth(token)
        .json(&json!({
            "valueInputOption": "USER_ENTERED",
            "data": [{
                "range": range,
                "majorDimension": "ROWS",
                "values": rows,
            }]
        }))
        .send()
        .await?
        .error_for_status()?;
    Ok(())
}

pub async fn upload_to_google_sheets(
    token: &str,
    spreadsheet_id: &str,
    facturas: &[FacturaRow],
    notas: &[NotaCreditoRow],
    detalles: &[DetalleRow],
    resumen_facturas: &[ResumenCompradorCuatrimestre],
    resumen_notas: &[ResumenNotaCreditoCuatrimestre],
    reporte_fecha: &str,
) -> Result<(), Box<dyn std::error::Error>> {
    let client = Client::new();
    
    let spreadsheet_title = format!("reporte_facturas_{}", reporte_fecha);
    rename_spreadsheet(&client, spreadsheet_id, token, &spreadsheet_title).await?;
    
    let fecha_sheet = format!("reporte_facturas_{}", reporte_fecha);
    let sheets = vec![fecha_sheet.as_str(), "Facturas", "NotasCredito", "Detalle", "Resumen_Facturas", "Resumen_Notas", "Compradores", "Dashboard"];
    create_missing_sheets(&client, spreadsheet_id, token, &sheets).await?;

    for sheet in &sheets {
        clear_sheet(&client, spreadsheet_id, token, sheet).await?;
    }

    let mut facturas_rows = Vec::new();
    facturas_rows.push(vec![
        "Serial".to_string(), "ZIP".to_string(), "XML".to_string(), "Tipo".to_string(), "Número".to_string(), "Fecha".to_string(),
        "Vendedor".to_string(), "NIT Vendedor".to_string(), "Dirección".to_string(), "Teléfono".to_string(), "Email".to_string(),
        "NIT Comprador".to_string(), "Subtotal".to_string(), "IVA %".to_string(), "IVA $".to_string(), "Total".to_string(), "CUFE/CUDE".to_string(), "Estado".to_string(), "Procesado".to_string(),
    ]);
    for f in facturas {
        facturas_rows.push(vec![
            f.serial.to_string(), f.nombre_zip.clone(), f.archivo_xml.clone(), f.tipo_documento.clone(), f.numero.clone(), f.fecha.clone(),
            f.vendedor_nombre.clone(), f.vendedor_nit.clone(), f.vendedor_direccion.clone(), f.vendedor_telefono.clone(), f.vendedor_email.clone(),
            f.comprador_nit.clone(), f.subtotal.clone(), f.iva_porcentaje.clone(), f.iva_valor.clone(), f.total.clone(), f.cufe_cude.clone(), f.estado.clone(), f.procesado.clone(),
        ]);
    }
    write_sheet_values(&client, spreadsheet_id, token, "Facturas", &facturas_rows).await?;

    let mut notas_rows = Vec::new();
    notas_rows.push(vec![
        "Serial".to_string(), "ZIP".to_string(), "XML".to_string(), "Tipo".to_string(), "Número".to_string(), "Fecha".to_string(),
        "Vendedor".to_string(), "NIT Vendedor".to_string(), "Dirección".to_string(), "Teléfono".to_string(), "Email".to_string(),
        "NIT Comprador".to_string(), "Subtotal".to_string(), "IVA %".to_string(), "IVA $".to_string(), "Total".to_string(), "CUFE/CUDE".to_string(), "Estado".to_string(), "Procesado".to_string(), "Factura Original".to_string(),
    ]);
    for n in notas {
        notas_rows.push(vec![
            n.serial.to_string(), n.nombre_zip.clone(), n.archivo_xml.clone(), n.tipo_documento.clone(), n.numero.clone(), n.fecha.clone(),
            n.vendedor_nombre.clone(), n.vendedor_nit.clone(), n.vendedor_direccion.clone(), n.vendedor_telefono.clone(), n.vendedor_email.clone(),
            n.comprador_nit.clone(), n.subtotal.clone(), n.iva_porcentaje.clone(), n.iva_valor.clone(), n.total.clone(), n.cufe_cude.clone(), n.estado.clone(), n.procesado.clone(), n.factura_original.clone(),
        ]);
    }
    write_sheet_values(&client, spreadsheet_id, token, "NotasCredito", &notas_rows).await?;

    let mut detalle_rows = Vec::new();
    detalle_rows.push(vec![
        "Serial Factura".to_string(), "ZIP".to_string(), "Nº Documento".to_string(), "NIT Comprador".to_string(), "NIT Vendedor".to_string(), "Tipo Documento".to_string(),
        "Línea".to_string(), "Código Producto".to_string(), "Descripción".to_string(), "Cantidad".to_string(),
        "Valor Unitario".to_string(), "Valor Total".to_string(), "IVA %".to_string(), "IVA $".to_string(), "Factura Original".to_string(), "Nota Crédito N°".to_string(),
    ]);
    for d in detalles {
        detalle_rows.push(vec![
            d.serial_factura.to_string(), d.nombre_zip.clone(), d.numero_factura.clone(), d.comprador_nit.clone(), d.vendedor_nit.clone(), d.tipo_documento.clone(),
            d.linea.clone(), d.codigo_producto.clone(), d.descripcion.clone(), d.cantidad.clone(),
            d.valor_unitario.clone(), d.valor_total.clone(), d.iva_porcentaje.clone(), d.iva_valor.clone(), d.factura_original.clone(), d.nota_credito_numero.clone(),
        ]);
    }
    write_sheet_values(&client, spreadsheet_id, token, "Detalle", &detalle_rows).await?;

    let mut compradores_rows = Vec::new();
    compradores_rows.push(vec![
        "NIT Comprador".to_string(), "NIT Vendedor".to_string(), "Vendedor".to_string(),
        "Total Facturas".to_string(), "Total Notas".to_string(), "Total General".to_string(),
    ]);
    let mut compradores_map: std::collections::HashMap<(String, String, String), (f64, f64, f64)> = std::collections::HashMap::new();
    for f in facturas {
        let key = (f.comprador_nit.clone(), f.vendedor_nit.clone(), f.vendedor_nombre.clone());
        let entry = compradores_map.entry(key).or_insert((0.0, 0.0, 0.0));
        let total = f.total.parse::<f64>().unwrap_or(0.0);
        entry.0 += total;
        entry.2 += total;
    }
    for n in notas {
        let key = (n.comprador_nit.clone(), n.vendedor_nit.clone(), n.vendedor_nombre.clone());
        let entry = compradores_map.entry(key).or_insert((0.0, 0.0, 0.0));
        let total = n.total.parse::<f64>().unwrap_or(0.0);
        entry.1 += total;
        entry.2 += total;
    }
    let mut compradores_entries: Vec<_> = compradores_map.into_iter().collect();
    compradores_entries.sort_by(|(a, _), (b, _)| a.cmp(b));
    for ((comprador, vendedor_nit, vendedor_nombre), (facturas_total, notas_total, total_general)) in compradores_entries {
        compradores_rows.push(vec![
            comprador,
            vendedor_nit,
            vendedor_nombre,
            format!("{:.2}", facturas_total),
            format!("{:.2}", notas_total),
            format!("{:.2}", total_general),
        ]);
    }
    write_sheet_values(&client, spreadsheet_id, token, "Compradores", &compradores_rows).await?;

    let mut resumen_facturas_rows = Vec::new();
    resumen_facturas_rows.push(vec![
        "NIT Comprador".to_string(), "Año".to_string(), "Cuatrimestre".to_string(), "Período".to_string(), "Nº Facturas".to_string(),
        "Subtotal".to_string(), "IVA 19%".to_string(), "IVA 5%".to_string(), "Total IVA".to_string(), "Total General".to_string(),
    ]);
    for r in resumen_facturas {
        resumen_facturas_rows.push(vec![
            r.comprador_nit.clone(), r.ano.clone(), r.cuatrimestre.clone(), r.periodo.clone(), r.total_facturas.to_string(),
            r.total_subtotal.clone(), r.total_iva_19.clone(), r.total_iva_5.clone(), r.total_iva_general.clone(), r.total_general.clone(),
        ]);
    }
    write_sheet_values(&client, spreadsheet_id, token, "Resumen_Facturas", &resumen_facturas_rows).await?;

    let mut resumen_notas_rows = Vec::new();
    resumen_notas_rows.push(vec![
        "NIT Comprador".to_string(), "Año".to_string(), "Cuatrimestre".to_string(), "Período".to_string(), "Nº Notas".to_string(),
        "Subtotal".to_string(), "IVA 19%".to_string(), "IVA 5%".to_string(), "Total IVA".to_string(), "Total General".to_string(), "Facturas Asociadas".to_string(),
    ]);
    for r in resumen_notas {
        resumen_notas_rows.push(vec![
            r.comprador_nit.clone(), r.ano.clone(), r.cuatrimestre.clone(), r.periodo.clone(), r.total_notas.to_string(),
            r.total_subtotal.clone(), r.total_iva_19.clone(), r.total_iva_5.clone(), r.total_iva_general.clone(), r.total_general.clone(), r.facturas_asociadas.clone(),
        ]);
    }
    write_sheet_values(&client, spreadsheet_id, token, "Resumen_Notas", &resumen_notas_rows).await?;

    let mut reporte_rows = Vec::new();
    reporte_rows.push(vec![format!("Reporte: {}", reporte_fecha), "".to_string(), "".to_string()]);
    reporte_rows.push(vec![format!("Generado: {}", chrono::Local::now().format("%Y-%m-%d %H:%M:%S")), "".to_string(), "".to_string()]);
    reporte_rows.push(vec!["".to_string(), "".to_string(), "".to_string()]);
    reporte_rows.push(vec![format!("Total Facturas: {}", facturas.len().to_string()), format!("Total Notas: {}", notas.len().to_string()), format!("Total Detalle: {}", detalles.len().to_string())]);
    write_sheet_values(&client, spreadsheet_id, token, &fecha_sheet, &reporte_rows).await?;

    let locale = get_spreadsheet_locale(&client, spreadsheet_id, token).await.unwrap_or_else(|_| "en_US".to_string());
    let sep = get_formula_separator(&locale);
    
    let sheet_info = get_sheets_info(&client, spreadsheet_id, token).await?;
    if let Some(&dashboard_id) = sheet_info.get("Dashboard") {
        let mut dashboard_rows = Vec::new();
        dashboard_rows.push(vec!["Dashboard".to_string(), "".to_string(), "".to_string()]);
        dashboard_rows.push(vec!["Comprador".to_string(), "".to_string(), "".to_string()]);
        dashboard_rows.push(vec!["Vendedor".to_string(), "".to_string(), "".to_string()]);
        dashboard_rows.push(vec!["Documento".to_string(), "".to_string(), "".to_string()]);
        dashboard_rows.push(vec!["".to_string(), "" .to_string(), "".to_string()]);
        dashboard_rows.push(vec!["Detalle".to_string(), "".to_string(), "".to_string()]);

        let detalle = if sep == ";" {
            r#"=IF(OR(B2="";B3="";B4="");"Selecciona Comprador/Vendedor/Documento";IFERROR(FILTER(Detalle!A2:P10000;Detalle!D2:D10000=B2;Detalle!E2:E10000=REGEXEXTRACT(B3;"[^|]+$");Detalle!C2:C10000=REGEXEXTRACT(B4;"^[^|]+"));"No hay detalle"))"#
        } else {
            r#"=IF(OR(B2="",B3="",B4=""),"Selecciona Comprador/Vendedor/Documento",IFERROR(FILTER(Detalle!A2:P10000,Detalle!D2:D10000=B2,Detalle!E2:E10000=REGEXEXTRACT(B3,"[^|]+$"),Detalle!C2:C10000=REGEXEXTRACT(B4,"^[^|]+")),"No hay detalle"))"#
        }.to_string();

        let compradores = if sep == ";" {
            r#"=SORT(UNIQUE(FILTER(Facturas!L2:L10000;Facturas!L2:L10000<>"")))"#
        } else {
            r#"=SORT(UNIQUE(FILTER(Facturas!L2:L10000,Facturas!L2:L10000<>"")))"#
        }.to_string();

        let vendedores = if sep == ";" {
            r#"=IF(B2="";"";SORT(UNIQUE(FILTER(Facturas!G2:G10000 & " | " & Facturas!H2:H10000;Facturas!L2:L10000=B2;Facturas!G2:G10000<>""))))"#
        } else {
            r#"=IF(B2="","",SORT(UNIQUE(FILTER(Facturas!G2:G10000 & " | " & Facturas!H2:H10000,Facturas!L2:L10000=B2,Facturas!G2:G10000<>""))))"#
        }.to_string();

        let documentos = if sep == ";" {
            r#"=IF(OR(B2="";B3="");"";SORT(UNIQUE(FILTER(Facturas!E2:E10000 & " | " & Facturas!F2:F10000;Facturas!L2:L10000=B2;Facturas!H2:H10000=REGEXEXTRACT(B3;"[^|]+$");Facturas!E2:E10000<>""))))"#
        } else {
            r#"=IF(OR(B2="",B3=""),"",SORT(UNIQUE(FILTER(Facturas!E2:E10000 & " | " & Facturas!F2:F10000,Facturas!L2:L10000=B2,Facturas!H2:H10000=REGEXEXTRACT(B3,"[^|]+$"),Facturas!E2:E10000<>""))))"#
        }.to_string();

        dashboard_rows.push(vec![detalle, "".to_string(), "".to_string()]);
        dashboard_rows.push(vec!["".to_string(), "".to_string(), "".to_string()]);
        dashboard_rows.push(vec!["".to_string(), "" .to_string(), "".to_string()]);
        dashboard_rows.push(vec!["".to_string(), "".to_string(), "".to_string(), "".to_string(), "".to_string(), "".to_string(), "".to_string(), "".to_string(), "".to_string(), "".to_string(), "".to_string(), "".to_string(), "Compradores".to_string(), "Vendedores".to_string(), "Documentos".to_string()]);
        dashboard_rows.push(vec!["".to_string(), "" .to_string(), "".to_string(), "".to_string(), "".to_string(), "".to_string(), "".to_string(), "".to_string(), "".to_string(), "".to_string(), "".to_string(), "".to_string(), compradores, vendedores, documentos]);

        write_sheet_values(&client, spreadsheet_id, token, "Dashboard", &dashboard_rows).await?;
        set_data_validation(&client, spreadsheet_id, token, dashboard_id, 1, 2, 1, 2, "Dashboard!M13:M").await?;
        set_data_validation(&client, spreadsheet_id, token, dashboard_id, 2, 3, 1, 2, "Dashboard!N13:N").await?;
        set_data_validation(&client, spreadsheet_id, token, dashboard_id, 3, 4, 1, 2, "Dashboard!O13:O").await?;
    }

    Ok(())
}
