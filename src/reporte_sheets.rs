use std::collections::{BTreeMap, HashMap, HashSet};
use reqwest::Client;
use serde_json::json;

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

async fn spreadsheet_exists(
    client: &Client,
    token: &str,
    spreadsheet_id: &str,
) -> Result<bool, Box<dyn std::error::Error>> {
    let url = format!(
        "https://sheets.googleapis.com/v4/spreadsheets/{}?fields=spreadsheetId",
        spreadsheet_id
    );
    let response = client.get(&url).bearer_auth(token).send().await?;
    if response.status().is_success() {
        return Ok(true);
    }
    if response.status().as_u16() == 404 {
        return Ok(false);
    }
    let status = response.status();
    let body = response.text().await?;
    Err(format!("spreadsheet_exists failed: {} - {}", status, body).into())
}

async fn ensure_spreadsheet_id(
    client: &Client,
    token: &str,
    reporte_fecha: &str,
    env_id: Option<String>,
    config_slot: &mut Option<String>,
    label: &str,
    env_var_hint: &str,
    title_prefix: &str,
    initial_sheet_title: &str,
) -> Result<String, Box<dyn std::error::Error>> {
    if let Some(ref id) = env_id {
        if spreadsheet_exists(client, token, id).await? {
            return Ok(id.clone());
        }
        println!(
            "⚠️ {} apunta a un archivo eliminado (ID: {}).",
            env_var_hint, id
        );
        if let Some(ref config_id) = config_slot {
            if spreadsheet_exists(client, token, config_id).await? {
                println!(
                    "   Usando ID válido de {}: {}",
                    google_sheets_config::CONFIG_FILENAME, config_id
                );
                return Ok(config_id.clone());
            }
        }
        println!("   Se creará un Google Sheet nuevo.");
    } else if let Some(ref id) = config_slot {
        if spreadsheet_exists(client, token, id).await? {
            return Ok(id.clone());
        }
        println!(
            "⚠️ El ID en {} para {} ya no existe ({}). Se creará uno nuevo.",
            google_sheets_config::CONFIG_FILENAME,
            label,
            id
        );
        *config_slot = None;
    }

    let title = format!("{}_{}", title_prefix, reporte_fecha);
    let id = create_spreadsheet(client, token, &title, initial_sheet_title).await?;
    println!(
        "📄 Google Sheet de {} creado: {}",
        label,
        google_sheets_config::spreadsheet_url(&id)
    );
    *config_slot = Some(id.clone());
    Ok(id)
}

/// Resuelve IDs: variable de entorno > google_sheets.json > crear por API.
/// Si el archivo fue eliminado en Drive, crea uno nuevo y actualiza `google_sheets.json`.
pub async fn resolve_spreadsheet_ids(
    token: &str,
    reporte_fecha: &str,
    env_consolidado: Option<String>,
    config: &mut GoogleSheetsConfig,
) -> Result<Option<String>, Box<dyn std::error::Error>> {
    let client = Client::new();

    let consolidado_id = ensure_spreadsheet_id(
        &client,
        token,
        reporte_fecha,
        env_consolidado,
        &mut config.consolidado_spreadsheet_id,
        "consolidado",
        "GOOGLE_SHEET_CONSOLIDADO_ID",
        "consolidado_facturas",
        "Datos",
    )
    .await?;

    google_sheets_config::save_config(config)?;
    println!(
        "💾 IDs guardados en {} (las próximas ejecuciones los reutilizarán)",
        google_sheets_config::CONFIG_FILENAME
    );

    Ok(Some(consolidado_id))
}

struct DocumentoMeta {
    fecha: String,
    vendedor_nombre: String,
    subtotal: String,
    iva_valor: String,
    total: String,
    numero: String,
    es_nota_credito: bool,
    nombre_zip: String,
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

#[derive(Clone, Debug)]
pub enum CellValue {
    Text(String),
    Number(f64),
    Empty,
}

impl CellValue {
    fn text(s: impl Into<String>) -> Self {
        CellValue::Text(s.into())
    }

    fn from_monto(s: &str) -> Self {
        parse_monto(s)
            .map(CellValue::Number)
            .unwrap_or_else(|| CellValue::Text(s.to_string()))
    }

    fn empty() -> Self {
        CellValue::Empty
    }
}

fn parse_monto(s: &str) -> Option<f64> {
    let t = s.trim().replace('$', "").replace(' ', "");
    if t.is_empty() {
        return None;
    }
    if let Ok(n) = t.parse::<f64>() {
        return Some(n);
    }
    let cleaned: String = t.chars().filter(|c| c.is_ascii_digit() || *c == '.' || *c == ',').collect();
    if cleaned.contains(',') && cleaned.contains('.') {
        let normalized = cleaned.replace('.', "").replace(',', ".");
        return normalized.parse().ok();
    }
    if cleaned.contains(',') {
        return cleaned.replace(',', ".").parse().ok();
    }
    cleaned.parse().ok()
}

fn cell_to_json(c: &CellValue) -> serde_json::Value {
    match c {
        CellValue::Text(s) => json!(s),
        CellValue::Number(n) => json!(*n),
        CellValue::Empty => json!(""),
    }
}

fn sumar_columna_monto(filas: &[Vec<CellValue>], col: usize) -> Option<f64> {
    let mut total = 0.0;
    let mut hay = false;
    for fila in filas {
        if let CellValue::Number(n) = &fila[col] {
            total += n;
            hay = true;
        }
    }
    hay.then_some(total)
}

#[derive(Clone)]
pub struct RowGroupSpec {
    pub start: usize,
    pub end: usize,
    pub depth: i64,
    pub collapsed: bool,
}

pub struct ConsolidadoSheet {
    pub rows: Vec<Vec<CellValue>>,
    pub row_groups: Vec<RowGroupSpec>,
    pub summary_row_indices: Vec<usize>,
}

fn periodo_etiqueta(ano: &str, periodo: &str) -> String {
    format!("{} - {}", ano, periodo)
}

fn clave_periodo(comprador: &str, fecha: &str) -> Option<(String, String, String, String)> {
    let (ano, cuatrimestre, periodo) = obtener_cuatrimestre(fecha)?;
    Some((
        comprador.to_string(),
        ano.to_string(),
        cuatrimestre,
        periodo,
    ))
}

fn encabezado_consolidado() -> Vec<CellValue> {
    vec![
        CellValue::text("cuatrimestre"),
        CellValue::text("nit_comprador"),
        CellValue::text("nit_vendedor"),
        CellValue::text("nombre_vendedor"),
        CellValue::text("tipo_documento"),
        CellValue::text("total_base"),
        CellValue::text("total_iva"),
        CellValue::text("total"),
        CellValue::text("id"),
        CellValue::text("concepto"),
        CellValue::text("valor_base_detalle"),
        CellValue::text("valor_base_detalle_iva"),
        CellValue::text("valor_base_total"),
    ]
}

fn fila_resumen_facturas(r: &ResumenCompradorCuatrimestre) -> Vec<CellValue> {
    vec![
        CellValue::text(periodo_etiqueta(&r.ano, &r.periodo)),
        CellValue::text(&r.comprador_nit),
        CellValue::empty(),
        CellValue::empty(),
        CellValue::text("resumen"),
        CellValue::from_monto(&r.total_subtotal),
        CellValue::from_monto(&r.total_iva_general),
        CellValue::from_monto(&r.total_general),
        CellValue::text(format!("{} facturas", r.total_facturas)),
        CellValue::empty(),
        CellValue::empty(),
        CellValue::empty(),
        CellValue::empty(),
    ]
}

fn fila_resumen_notas(r: &ResumenNotaCreditoCuatrimestre) -> Vec<CellValue> {
    let facturas_txt = if r.facturas_asociadas.is_empty() || r.facturas_asociadas == "No especificadas" {
        CellValue::empty()
    } else {
        CellValue::text(format!("Facturas anuladas: {}", r.facturas_asociadas))
    };
    vec![
        CellValue::text(periodo_etiqueta(&r.ano, &r.periodo)),
        CellValue::text(&r.comprador_nit),
        CellValue::empty(),
        CellValue::empty(),
        CellValue::text("resumen"),
        CellValue::from_monto(&r.total_subtotal),
        CellValue::from_monto(&r.total_iva_general),
        CellValue::from_monto(&r.total_general),
        CellValue::text(format!("{} notas credito", r.total_notas)),
        facturas_txt,
        CellValue::empty(),
        CellValue::empty(),
        CellValue::empty(),
    ]
}

fn fila_resumen_vendedor(
    periodo: &str,
    comprador_nit: &str,
    vendedor_nit: &str,
    vendedor_nombre: &str,
    lineas: &[Vec<CellValue>],
) -> Vec<CellValue> {
    let base = sumar_columna_monto(lineas, 10).unwrap_or(0.0);
    let iva = sumar_columna_monto(lineas, 11).unwrap_or(0.0);
    let total_lineas = sumar_columna_monto(lineas, 12).unwrap_or(base + iva);
    let num_docs = lineas
        .iter()
        .map(|l| {
            (
                l.get(4).and_then(|c| match c {
                    CellValue::Text(s) => Some(s.as_str()),
                    _ => None,
                }),
                l.get(8).and_then(|c| match c {
                    CellValue::Text(s) => Some(s.as_str()),
                    _ => None,
                }),
            )
        })
        .collect::<HashSet<_>>()
        .len();
    vec![
        CellValue::text(periodo),
        CellValue::text(comprador_nit),
        CellValue::text(vendedor_nit),
        CellValue::text(vendedor_nombre),
        CellValue::text("resumen vendedor"),
        CellValue::Number(base),
        CellValue::Number(iva),
        CellValue::Number(total_lineas),
        CellValue::text(format!("{} docs", num_docs)),
        CellValue::text(format!("{} líneas", lineas.len())),
        CellValue::empty(),
        CellValue::empty(),
        CellValue::empty(),
    ]
}

fn fila_resumen_documento(
    periodo: &str,
    comprador_nit: &str,
    vendedor_nit: &str,
    vendedor_nombre: &str,
    tipo: &str,
    id: &str,
    lineas: &[Vec<CellValue>],
) -> Vec<CellValue> {
    let base = match lineas.first().and_then(|l| l.get(5)) {
        Some(CellValue::Number(n)) => *n,
        _ => sumar_columna_monto(lineas, 10).unwrap_or(0.0),
    };
    let iva = match lineas.first().and_then(|l| l.get(6)) {
        Some(CellValue::Number(n)) => *n,
        _ => sumar_columna_monto(lineas, 11).unwrap_or(0.0),
    };
    let total = match lineas.first().and_then(|l| l.get(7)) {
        Some(CellValue::Number(n)) => *n,
        _ => sumar_columna_monto(lineas, 12).unwrap_or(0.0),
    };

    vec![
        CellValue::text(periodo),
        CellValue::text(comprador_nit),
        CellValue::text(vendedor_nit),
        CellValue::text(vendedor_nombre),
        CellValue::text(tipo),
        CellValue::Number(base),
        CellValue::Number(iva),
        CellValue::Number(total),
        CellValue::text(id),
        CellValue::text(format!("resumen documento ({} líneas)", lineas.len())),
        CellValue::empty(),
        CellValue::empty(),
        CellValue::empty(),
    ]
}

fn fila_detalle_consolidado(d: &DetalleRow, meta: &DocumentoMeta) -> Vec<CellValue> {
    let es_nota = d.tipo_documento.contains("Nota") || meta.es_nota_credito;
    let id = if es_nota && !d.nota_credito_numero.is_empty() {
        d.nota_credito_numero.clone()
    } else {
        meta.numero.clone()
    };
    let id_con_fecha = format!("{} ({}) [{}]", id, meta.fecha, meta.nombre_zip);
    let base_linea = parse_monto(&d.valor_total).unwrap_or(0.0);
    let iva_linea = parse_monto(&d.iva_valor).unwrap_or(0.0);
    vec![
        CellValue::text(cuatrimestre_desde_fecha(&meta.fecha)),
        CellValue::text(&d.comprador_nit),
        CellValue::text(&d.vendedor_nit),
        CellValue::text(&meta.vendedor_nombre),
        CellValue::text(tipo_documento_etiqueta(es_nota)),
        CellValue::from_monto(&meta.subtotal),
        CellValue::from_monto(&meta.iva_valor),
        CellValue::from_monto(&meta.total),
        CellValue::text(id_con_fecha),
        CellValue::text(&d.descripcion),
        CellValue::Number(base_linea),
        CellValue::Number(iva_linea),
        CellValue::Number(base_linea + iva_linea),
    ]
}

fn agrupar_por_vendedor(
    filas: &[Vec<CellValue>],
) -> BTreeMap<(String, String), Vec<Vec<CellValue>>> {
    let mut map: BTreeMap<(String, String), Vec<Vec<CellValue>>> = BTreeMap::new();
    for fila in filas {
        let nit = match &fila[2] {
            CellValue::Text(s) => s.clone(),
            _ => String::new(),
        };
        let nombre = match &fila[3] {
            CellValue::Text(s) => s.clone(),
            _ => String::new(),
        };
        map.entry((nit, nombre)).or_default().push(fila.clone());
    }
    map
}

fn agrupar_por_documento(
    filas: &[Vec<CellValue>],
) -> BTreeMap<(String, String), Vec<Vec<CellValue>>> {
    let mut map: BTreeMap<(String, String), Vec<Vec<CellValue>>> = BTreeMap::new();
    for fila in filas {
        let id = match &fila[8] {
            CellValue::Text(s) => s.clone(),
            _ => String::new(),
        };
        let tipo = match &fila[4] {
            CellValue::Text(s) => s.clone(),
            _ => String::new(),
        };
        map.entry((id, tipo)).or_default().push(fila.clone());
    }
    map
}

fn registrar_grupo(
    row_groups: &mut Vec<RowGroupSpec>,
    start: usize,
    end: usize,
    depth: i64,
) {
    if end > start {
        row_groups.push(RowGroupSpec {
            start,
            end,
            depth,
            collapsed: true,
        });
    }
}

/// Cuatrimestre+comprador → vendedor → documento (factura/nota credito) → líneas de detalle.
fn push_arbol_periodo_comprador(
    rows: &mut Vec<Vec<CellValue>>,
    row_groups: &mut Vec<RowGroupSpec>,
    summary_row_indices: &mut Vec<usize>,
    periodo: &str,
    comprador_nit: &str,
    filas: &[Vec<CellValue>],
) {
    if filas.is_empty() {
        return;
    }

    let bloque_comprador_start = rows.len();

    let mut vendedores: Vec<_> = agrupar_por_vendedor(filas).into_iter().collect();
    vendedores.sort_by(|(_, lineas_a), (_, lineas_b)| {
        let base_a = sumar_columna_monto(lineas_a, 10).unwrap_or(0.0);
        let iva_a = sumar_columna_monto(lineas_a, 11).unwrap_or(0.0);
        let total_a = sumar_columna_monto(lineas_a, 12).unwrap_or(base_a + iva_a);

        let base_b = sumar_columna_monto(lineas_b, 10).unwrap_or(0.0);
        let iva_b = sumar_columna_monto(lineas_b, 11).unwrap_or(0.0);
        let total_b = sumar_columna_monto(lineas_b, 12).unwrap_or(base_b + iva_b);

        total_b.partial_cmp(&total_a).unwrap_or(std::cmp::Ordering::Equal)
    });

    for ((v_nit, v_nombre), lineas_v) in vendedores {
        summary_row_indices.push(rows.len());
        rows.push(fila_resumen_vendedor(
            periodo,
            comprador_nit,
            &v_nit,
            &v_nombre,
            &lineas_v,
        ));

        let bloque_vendedor_start = rows.len();

        for ((id, tipo), lineas_doc) in agrupar_por_documento(&lineas_v) {
            summary_row_indices.push(rows.len());
            rows.push(fila_resumen_documento(
                periodo,
                comprador_nit,
                &v_nit,
                &v_nombre,
                &tipo,
                &id,
                &lineas_doc,
            ));

            let detalle_start = rows.len();
            for linea in lineas_doc {
                rows.push(linea);
            }
            registrar_grupo(row_groups, detalle_start, rows.len(), 3);
        }

        registrar_grupo(row_groups, bloque_vendedor_start, rows.len(), 2);
    }

    registrar_grupo(row_groups, bloque_comprador_start, rows.len(), 1);
}

pub fn build_consolidado_sheet(
    facturas: &[FacturaRow],
    notas: &[NotaCreditoRow],
    detalles: &[DetalleRow],
    resumen_facturas: &[ResumenCompradorCuatrimestre],
    resumen_notas: &[ResumenNotaCreditoCuatrimestre],
) -> ConsolidadoSheet {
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
                nombre_zip: f.nombre_zip.clone(),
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
                nombre_zip: n.nombre_zip.clone(),
            },
        );
    }

    let mut detalles_por_grupo: HashMap<(String, String, String, String), Vec<Vec<CellValue>>> =
        HashMap::new();

    for d in detalles {
        let Some(meta) = por_serial.get(&d.serial_factura) else {
            continue;
        };
        let Some(key) = clave_periodo(&d.comprador_nit, &meta.fecha) else {
            continue;
        };
        detalles_por_grupo
            .entry(key)
            .or_default()
            .push(fila_detalle_consolidado(d, meta));
    }

    for filas in detalles_por_grupo.values_mut() {
        filas.sort_by(|a, b| {
            let ta = match &a[4] {
                CellValue::Text(s) => s.as_str(),
                _ => "",
            };
            let tb = match &b[4] {
                CellValue::Text(s) => s.as_str(),
                _ => "",
            };
            let ia = match &a[8] {
                CellValue::Text(s) => s.as_str(),
                _ => "",
            };
            let ib = match &b[8] {
                CellValue::Text(s) => s.as_str(),
                _ => "",
            };
            let ca = match &a[9] {
                CellValue::Text(s) => s.as_str(),
                _ => "",
            };
            let cb = match &b[9] {
                CellValue::Text(s) => s.as_str(),
                _ => "",
            };
            ta.cmp(tb).then(ia.cmp(ib)).then(ca.cmp(cb))
        });
    }

    let mut rows = vec![encabezado_consolidado()];
    let mut row_groups = Vec::new();
    let mut summary_row_indices = Vec::new();
    let mut claves_periodo: HashSet<(String, String, String, String)> = HashSet::new();

    type ClavePeriodo = (String, String, String, String);

    let mut idx_facturas: Vec<usize> = (0..resumen_facturas.len()).collect();
    idx_facturas.sort_by(|&a, &b| {
        let ra = &resumen_facturas[a];
        let rb = &resumen_facturas[b];
        ra.ano
            .cmp(&rb.ano)
            .then(ra.cuatrimestre.cmp(&rb.cuatrimestre))
            .then(ra.comprador_nit.cmp(&rb.comprador_nit))
    });

    for &i in &idx_facturas {
        let r = &resumen_facturas[i];
        let key: ClavePeriodo = (
            r.comprador_nit.clone(),
            r.ano.clone(),
            r.cuatrimestre.clone(),
            r.periodo.clone(),
        );
        claves_periodo.insert(key.clone());
        let periodo = periodo_etiqueta(&r.ano, &r.periodo);

        summary_row_indices.push(rows.len());
        rows.push(fila_resumen_facturas(r));

        if let Some(filas) = detalles_por_grupo.get(&key) {
            push_arbol_periodo_comprador(
                &mut rows,
                &mut row_groups,
                &mut summary_row_indices,
                &periodo,
                &r.comprador_nit,
                filas,
            );
        }
    }

    let mut idx_notas: Vec<usize> = (0..resumen_notas.len()).collect();
    idx_notas.sort_by(|&a, &b| {
        let ra = &resumen_notas[a];
        let rb = &resumen_notas[b];
        ra.ano
            .cmp(&rb.ano)
            .then(ra.cuatrimestre.cmp(&rb.cuatrimestre))
            .then(ra.comprador_nit.cmp(&rb.comprador_nit))
    });

    for &i in &idx_notas {
        let r = &resumen_notas[i];
        let key: ClavePeriodo = (
            r.comprador_nit.clone(),
            r.ano.clone(),
            r.cuatrimestre.clone(),
            r.periodo.clone(),
        );
        if claves_periodo.contains(&key) {
            continue;
        }
        claves_periodo.insert(key.clone());
        let periodo = periodo_etiqueta(&r.ano, &r.periodo);

        summary_row_indices.push(rows.len());
        rows.push(fila_resumen_notas(r));

        if let Some(filas) = detalles_por_grupo.get(&key) {
            push_arbol_periodo_comprador(
                &mut rows,
                &mut row_groups,
                &mut summary_row_indices,
                &periodo,
                &r.comprador_nit,
                filas,
            );
        }
    }

    ConsolidadoSheet {
        rows,
        row_groups,
        summary_row_indices,
    }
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
        let (current_title, &sheet_id) = existing.iter().next().unwrap();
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

/// Elimina y vuelve a crear la pestaña para limpiar agrupaciones y formato previos.
async fn recreate_sheet_tab(
    client: &Client,
    spreadsheet_id: &str,
    token: &str,
    sheet_name: &str,
) -> Result<i64, Box<dyn std::error::Error>> {
    let existing = get_sheets_info(client, spreadsheet_id, token).await?;
    let mut requests = Vec::new();

    if existing.len() == 1 && existing.contains_key(sheet_name) {
        let old_sheet_id = existing[sheet_name];
        let temp_sheet_id = 987654321;
        requests.push(json!({
            "addSheet": {
                "properties": { "title": "temp_reset", "sheetId": temp_sheet_id }
            }
        }));
        requests.push(json!({ "deleteSheet": { "sheetId": old_sheet_id } }));
        requests.push(json!({
            "addSheet": {
                "properties": { "title": sheet_name }
            }
        }));
        requests.push(json!({ "deleteSheet": { "sheetId": temp_sheet_id } }));
    } else {
        if let Some(&sheet_id) = existing.get(sheet_name) {
            requests.push(json!({ "deleteSheet": { "sheetId": sheet_id } }));
        }
        requests.push(json!({
            "addSheet": {
                "properties": { "title": sheet_name }
            }
        }));
    }

    let url = format!(
        "https://sheets.googleapis.com/v4/spreadsheets/{}:batchUpdate",
        spreadsheet_id
    );
    let response = client
        .post(&url)
        .bearer_auth(token)
        .json(&json!({ "requests": requests }))
        .send()
        .await?;
    let status = response.status();
    let body: serde_json::Value = response.json().await?;
    if !status.is_success() {
        return Err(format!("recreate_sheet_tab failed: {} - {}", status, body).into());
    }

    let updated = get_sheets_info(client, spreadsheet_id, token).await?;
    updated
        .get(sheet_name)
        .copied()
        .ok_or_else(|| format!("No se encontró la pestaña '{}' tras recrearla", sheet_name).into())
}

async fn write_consolidado_values(
    client: &Client,
    spreadsheet_id: &str,
    token: &str,
    sheet_name: &str,
    rows: &[Vec<CellValue>],
) -> Result<(), Box<dyn std::error::Error>> {
    let values: Vec<Vec<serde_json::Value>> = rows
        .iter()
        .map(|row| row.iter().map(cell_to_json).collect())
        .collect();
    let range = format!("{}!A1", sheet_name);
    let url = format!(
        "https://sheets.googleapis.com/v4/spreadsheets/{}/values:batchUpdate",
        spreadsheet_id
    );
    client
        .post(&url)
        .bearer_auth(token)
        .json(&json!({
            "valueInputOption": "USER_ENTERED",
            "data": [{
                "range": range,
                "majorDimension": "ROWS",
                "values": values,
            }]
        }))
        .send()
        .await?
        .error_for_status()?;
    Ok(())
}

async fn spreadsheets_batch_update(
    client: &Client,
    spreadsheet_id: &str,
    token: &str,
    requests: Vec<serde_json::Value>,
    context: &str,
) -> Result<(), Box<dyn std::error::Error>> {
    if requests.is_empty() {
        return Ok(());
    }
    let url = format!(
        "https://sheets.googleapis.com/v4/spreadsheets/{}:batchUpdate",
        spreadsheet_id
    );
    for (chunk_idx, chunk) in requests.chunks(80).enumerate() {
        let response = client
            .post(&url)
            .bearer_auth(token)
            .json(&json!({ "requests": chunk }))
            .send()
            .await?;
        let status = response.status();
        let body = response.text().await?;
        if !status.is_success() {
            return Err(format!(
                "{} (lote {}) failed: {} - {}",
                context, chunk_idx + 1, status, body
            )
            .into());
        }
    }
    Ok(())
}

async fn apply_consolidado_layout(
    client: &Client,
    spreadsheet_id: &str,
    token: &str,
    sheet_id: i64,
    sheet: &ConsolidadoSheet,
    locale: &str,
) -> Result<(), Box<dyn std::error::Error>> {
    let number_pattern = get_number_format_pattern(locale);
    let row_count = sheet.rows.len().max(1) as i64;

    let mut format_requests = vec![json!({
        "updateSheetProperties": {
            "properties": {
                "sheetId": sheet_id,
                "gridProperties": { "frozenRowCount": 1 }
            },
            "fields": "gridProperties.frozenRowCount"
        }
    })];

    for col in [5, 6, 7, 10, 11, 12] {
        format_requests.push(json!({
            "repeatCell": {
                "range": {
                    "sheetId": sheet_id,
                    "startRowIndex": 1,
                    "endRowIndex": row_count,
                    "startColumnIndex": col,
                    "endColumnIndex": col + 1
                },
                "cell": {
                    "userEnteredFormat": {
                        "numberFormat": {
                            "type": "NUMBER",
                            "pattern": number_pattern
                        },
                        "horizontalAlignment": "RIGHT"
                    }
                },
                "fields": "userEnteredFormat(numberFormat,horizontalAlignment)"
            }
        }));
    }

    for &row_idx in &sheet.summary_row_indices {
        format_requests.push(json!({
            "repeatCell": {
                "range": {
                    "sheetId": sheet_id,
                    "startRowIndex": row_idx as i64,
                    "endRowIndex": row_idx as i64 + 1,
                    "startColumnIndex": 0,
                    "endColumnIndex": 13
                },
                "cell": {
                    "userEnteredFormat": {
                        "backgroundColor": { "red": 0.93, "green": 0.95, "blue": 0.98 },
                        "textFormat": { "bold": true }
                    }
                },
                "fields": "userEnteredFormat(backgroundColor,textFormat.bold)"
            }
        }));
    }

    spreadsheets_batch_update(
        client,
        spreadsheet_id,
        token,
        format_requests,
        "apply_consolidado_layout formato",
    )
    .await?;

    let mut groups = sheet.row_groups.clone();
    groups.sort_by(|a, b| b.depth.cmp(&a.depth).then(b.start.cmp(&a.start)));

    let mut add_group_requests = Vec::new();
    for g in &groups {
        if g.end <= g.start {
            continue;
        }
        add_group_requests.push(json!({
            "addDimensionGroup": {
                "range": {
                    "sheetId": sheet_id,
                    "dimension": "ROWS",
                    "startIndex": g.start as i64,
                    "endIndex": g.end as i64
                }
            }
        }));
    }

    spreadsheets_batch_update(
        client,
        spreadsheet_id,
        token,
        add_group_requests,
        "apply_consolidado_layout addDimensionGroup",
    )
    .await?;

    let mut collapse_requests = Vec::new();
    groups.sort_by(|a, b| a.depth.cmp(&b.depth).then(a.start.cmp(&b.start)));
    for g in &groups {
        if g.end <= g.start {
            continue;
        }
        collapse_requests.push(json!({
            "updateDimensionGroup": {
                "dimensionGroup": {
                    "range": {
                        "sheetId": sheet_id,
                        "dimension": "ROWS",
                        "startIndex": g.start as i64,
                        "endIndex": g.end as i64
                    },
                    "depth": g.depth,
                    "collapsed": true
                },
                "fields": "collapsed"
            }
        }));
    }

    spreadsheets_batch_update(
        client,
        spreadsheet_id,
        token,
        collapse_requests,
        "apply_consolidado_layout collapse",
    )
    .await?;

    Ok(())
}

pub async fn upload_consolidado_google_sheets(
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
    let sheet_name = "Datos";
    let spreadsheet_title = format!("consolidado_facturas_{}", reporte_fecha);

    rename_spreadsheet(&client, spreadsheet_id, token, &spreadsheet_title).await?;
    ensure_consolidado_sheet(&client, spreadsheet_id, token, sheet_name).await?;
    let sheet_id = recreate_sheet_tab(&client, spreadsheet_id, token, sheet_name).await?;

    let consolidado = build_consolidado_sheet(
        facturas,
        notas,
        detalles,
        resumen_facturas,
        resumen_notas,
    );
    let locale = get_spreadsheet_locale(&client, spreadsheet_id, token)
        .await
        .unwrap_or_else(|_| "es_CO".to_string());
    write_consolidado_values(&client, spreadsheet_id, token, sheet_name, &consolidado.rows).await?;
    apply_consolidado_layout(&client, spreadsheet_id, token, sheet_id, &consolidado, &locale).await?;
    println!(
        "📊 Consolidado: {} filas, {} grupos anidados (usa los + a la izquierda de cada fila resumen)",
        consolidado.rows.len(),
        consolidado.row_groups.len()
    );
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


pub fn get_number_format_pattern(_locale: &str) -> &'static str {
    "#,##0"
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



