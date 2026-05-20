use std::collections::HashMap;
use chrono::Local;
use crate::reporte_models::{FacturaRow, NotaCreditoRow, DetalleRow, ResumenCompradorCuatrimestre, ResumenNotaCreditoCuatrimestre};

pub fn generar_html(
    facturas: &[FacturaRow],
    notas: &[NotaCreditoRow],
    detalles: &[DetalleRow],
    resumen_compradores: &[ResumenCompradorCuatrimestre],
    resumen_notas: &[ResumenNotaCreditoCuatrimestre],
    reporte_fecha: &str,
) -> Result<String, Box<dyn std::error::Error>> {
    let filename = format!("reporte_facturas_{}.html", reporte_fecha);

    let mut detalle_por_doc: HashMap<String, Vec<&DetalleRow>> = HashMap::new();
    for d in detalles {
        let key = format!("{}|{}", d.tipo_documento, d.numero_factura);
        detalle_por_doc.entry(key).or_default().push(d);
    }

    let mut lineas_anuladas: HashMap<(String, String), bool> = HashMap::new();
    for nota in notas {
        if !nota.factura_original.is_empty() {
            let key_nota = format!("Nota Crédito|{}", nota.numero);
            if let Some(dets) = detalle_por_doc.get(&key_nota) {
                for d in dets {
                    lineas_anuladas.insert((nota.factura_original.clone(), d.linea.clone()), true);
                }
            }
        }
    }

    let mut facturas_por_comprador: HashMap<String, Vec<&FacturaRow>> = HashMap::new();
    for f in facturas {
        facturas_por_comprador.entry(f.comprador_nit.clone()).or_default().push(f);
    }
    let mut notas_por_comprador: HashMap<String, Vec<&NotaCreditoRow>> = HashMap::new();
    for n in notas {
        notas_por_comprador.entry(n.comprador_nit.clone()).or_default().push(n);
    }

    let mut compradores: Vec<String> = facturas_por_comprador.keys()
        .chain(notas_por_comprador.keys())
        .map(|s| s.clone())
        .collect::<std::collections::HashSet<_>>()
        .into_iter()
        .collect();
    compradores.sort();

    let mut docs_por_comprador_vendedor: HashMap<(String, String, String), (Vec<&FacturaRow>, Vec<&NotaCreditoRow>)> = HashMap::new();
    for f in facturas {
        let key = (f.comprador_nit.clone(), f.vendedor_nit.clone(), f.vendedor_nombre.clone());
        docs_por_comprador_vendedor.entry(key).or_insert((vec![], vec![])).0.push(f);
    }
    for n in notas {
        let key = (n.comprador_nit.clone(), n.vendedor_nit.clone(), n.vendedor_nombre.clone());
        docs_por_comprador_vendedor.entry(key).or_insert((vec![], vec![])).1.push(n);
    }

    let mut html = String::new();
    html.push_str(r#"<!DOCTYPE html>
<html lang="es">
<head>
    <meta charset="UTF-8">
    <title>Reporte de Facturas y Notas Crédito - DIAN</title>
    <style>
        body { font-family: Arial, sans-serif; margin: 20px; background-color: #f5f5f5; }
        h1 { color: #2c3e50; text-align: center; }
        h2 { color: #34495e; border-bottom: 2px solid #4CAF50; padding-bottom: 5px; }
        .container { max-width: 1400px; margin: 0 auto; background-color: white; padding: 20px; border-radius: 8px; box-shadow: 0 0 10px rgba(0,0,0,0.1); }
        details { margin-bottom: 10px; border: 1px solid #ddd; border-radius: 5px; padding: 5px; background-color: #fafafa; }
        summary { font-weight: bold; cursor: pointer; padding: 8px; background-color: #e9ecef; border-radius: 5px; }
        summary:hover { background-color: #dee2e6; }
        .level2 { margin-left: 20px; border-left: 2px solid #ccc; padding-left: 15px; margin-top: 5px; margin-bottom: 5px; }
        .level3 { margin-left: 35px; border-left: 2px solid #aaa; padding-left: 15px; }
        table { border-collapse: collapse; width: 100%; margin-top: 5px; font-size: 0.9em; }
        th, td { border: 1px solid #ddd; padding: 6px; text-align: left; }
        th { background-color: #4CAF50; color: white; }
        .resumen-table { width: auto; margin-bottom: 20px; background-color: #f8f9fa; }
        .search-box { margin-bottom: 20px; padding: 10px; background-color: #e9ecef; border-radius: 5px; }
        input { width: 300px; padding: 8px; border: 1px solid #ccc; border-radius: 4px; }
        button { padding: 8px 12px; margin-left: 5px; cursor: pointer; background-color: #007bff; color: white; border: none; border-radius: 4px; }
        button:hover { background-color: #0056b3; }
        .footer { text-align: center; margin-top: 30px; font-size: 0.8em; color: #6c757d; }
        .devuelto { text-decoration: line-through; color: #999; background-color: #f0f0f0; }
        .factura-original { font-size: 0.85em; color: #6c757d; margin-left: 10px; }
        .section { margin-bottom: 40px; }
        .badge-anulado { background-color: #dc3545; color: white; border-radius: 12px; padding: 2px 8px; font-size: 0.7em; margin-left: 10px; }
    </style>
    <script>
        function filterCompradores() {
            let input = document.getElementById('filterInput').value.toLowerCase();
            let compradores = document.querySelectorAll('.comprador');
            compradores.forEach(comp => {
                let text = comp.querySelector('summary').innerText.toLowerCase();
                comp.style.display = text.includes(input) ? '' : 'none';
            });
        }
        function expandAll() { document.querySelectorAll('details').forEach(d => d.open = true); }
        function collapseAll() { document.querySelectorAll('details').forEach(d => d.open = false); }
    </script>
</head>
<body>
<div class="container">
    <h1>📊 Reporte de Facturas y Notas Crédito DIAN</h1>
    <div class="search-box">
        <input type="text" id="filterInput" placeholder="Filtrar comprador por NIT..." onkeyup="filterCompradores()">
        <button onclick="expandAll()">Expandir todo</button>
        <button onclick="collapseAll()">Colapsar todo</button>
    </div>
"#);
    
    html.push_str("<h2>📈 Resumen de Facturas por Comprador y Cuatrimestre</h2>");
    html.push_str("<table class='resumen-table'><thead><tr><th>NIT Comprador</th><th>Año</th><th>Cuatrimestre</th><th>Período</th><th>Facturas</th><th>Subtotal</th><th>IVA 19%</th><th>IVA 5%</th><th>Total IVA</th><th>Total General</th></tr></thead><tbody>");
    for r in resumen_compradores {
        html.push_str(&format!(
            "<tr><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td></tr>",
            r.comprador_nit, r.ano, r.cuatrimestre, r.periodo, r.total_facturas,
            r.total_subtotal, r.total_iva_19, r.total_iva_5, r.total_iva_general, r.total_general
        ));
    }
    html.push_str("</tbody></table>");
    
    html.push_str("<h2>📉 Resumen de Notas Crédito por Comprador y Cuatrimestre</h2>");
    html.push_str("<table class='resumen-table'><thead><tr><th>NIT Comprador</th><th>Año</th><th>Cuatrimestre</th><th>Período</th><th>Notas</th><th>Subtotal</th><th>IVA 19%</th><th>IVA 5%</th><th>Total IVA</th><th>Total General</th><th>Facturas Asociadas</th></tr></thead><tbody>");
    for r in resumen_notas {
        html.push_str(&format!(
            "<tr><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td></tr>",
            r.comprador_nit, r.ano, r.cuatrimestre, r.periodo, r.total_notas,
            r.total_subtotal, r.total_iva_19, r.total_iva_5, r.total_iva_general, r.total_general, r.facturas_asociadas
        ));
    }
    html.push_str("</tbody></table>");
    
    html.push_str("<div class='section'><h2>📄 Detalle por Comprador y Vendedor</h2>");
    for comprador in &compradores {
        let facturas_comp = facturas_por_comprador.get(comprador).cloned().unwrap_or(vec![]);
        let notas_comp = notas_por_comprador.get(comprador).cloned().unwrap_or(vec![]);
        let total_facturas: f64 = facturas_comp.iter().map(|f| f.total.parse::<f64>().unwrap_or(0.0)).sum();
        let total_notas: f64 = notas_comp.iter().map(|n| n.total.parse::<f64>().unwrap_or(0.0)).sum();
        let total_gral = total_facturas + total_notas;
        
        html.push_str(&format!(
            "<details class='comprador'><summary>🏪 Comprador NIT: {} - Total facturas: ${:.2} - Total notas: ${:.2} - Total general: ${:.2}</summary>",
            comprador, total_facturas, total_notas, total_gral
        ));
        
        let mut vendedores_para_comprador: Vec<(String, String)> = docs_por_comprador_vendedor.keys()
            .filter(|(c, _, _)| c == comprador)
            .map(|(_, v_nit, v_nombre)| (v_nit.clone(), v_nombre.clone()))
            .collect::<std::collections::HashSet<_>>()
            .into_iter()
            .collect();
        vendedores_para_comprador.sort_by(|a, b| a.0.cmp(&b.0));
        
        for (v_nit, v_nombre) in vendedores_para_comprador {
            let key = (comprador.clone(), v_nit.clone(), v_nombre.clone());
            let (facturas_vend, notas_vend) = docs_por_comprador_vendedor.get(&key).map(|(f,n)| (f.clone(), n.clone())).unwrap_or((vec![], vec![]));
            let total_facturas_vend: f64 = facturas_vend.iter().map(|f| f.total.parse::<f64>().unwrap_or(0.0)).sum();
            let total_notas_vend: f64 = notas_vend.iter().map(|n| n.total.parse::<f64>().unwrap_or(0.0)).sum();
            let total_gral_vend = total_facturas_vend + total_notas_vend;
            
            html.push_str(&format!(
                "<details class='vendedor'><summary>🏢 Vendedor: {} (NIT: {}) - Total facturas: ${:.2} - Total notas: ${:.2} - Total general: ${:.2}</summary>",
                v_nombre, v_nit, total_facturas_vend, total_notas_vend, total_gral_vend
            ));
            html.push_str("<div class='level2'>");
            
            if !facturas_vend.is_empty() {
                html.push_str("<strong>📑 Facturas</strong>");
                for factura in facturas_vend {
                    let key_doc = format!("Factura|{}", factura.numero);
                    let tiene_detalle = detalle_por_doc.contains_key(&key_doc);
                    let tiene_anuladas = if let Some(dets) = detalle_por_doc.get(&key_doc) {
                        dets.iter().any(|d| lineas_anuladas.contains_key(&(factura.numero.clone(), d.linea.clone())))
                    } else { false };
                    let badge = if tiene_anuladas { " <span class='badge-anulado'>⚠️ Con ítems anulados</span>" } else { "" };
                    let pdf_link = if !factura.archivo_pdf.is_empty() {
                        format!(" <a href='facturas_pdf/{}' target='_blank'>[Ver PDF]</a>", factura.archivo_pdf)
                    } else {
                        String::new()
                    };
                    html.push_str(&format!(
                        "<details class='documento'><summary>🧾 Factura {} ({}) [{}] - Total: ${} (Subtotal: ${}, IVA {}: ${}){}{}</summary>",
                        factura.numero, factura.fecha, factura.nombre_zip, factura.total, factura.subtotal, factura.iva_porcentaje, factura.iva_valor, badge, pdf_link
                    ));
                    if tiene_detalle {
                        html.push_str("<div class='level3'><table><thead><tr><th>Línea</th><th>Código</th><th>Descripción</th><th>Cantidad</th><th>Valor Unitario</th><th>Valor Total</th><th>IVA %</th><th>IVA $</th></tr></thead><tbody>");
                        for d in detalle_por_doc.get(&key_doc).unwrap() {
                            let clase = if lineas_anuladas.contains_key(&(factura.numero.clone(), d.linea.clone())) { "devuelto" } else { "" };
                            html.push_str(&format!(
                                "<tr class='{}'><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td></tr>",
                                clase, d.linea, d.codigo_producto, d.descripcion, d.cantidad, d.valor_unitario, d.valor_total, d.iva_porcentaje, d.iva_valor
                            ));
                        }
                        html.push_str("</tbody></table></div>");
                    } else {
                        html.push_str("<p>No hay detalle de líneas disponible.</p>");
                    }
                    html.push_str("</details>");
                }
            }
            
            if !notas_vend.is_empty() {
                html.push_str("<strong>📑 Notas Crédito</strong>");
                for nota in notas_vend {
                    let key_doc = format!("Nota Crédito|{}", nota.numero);
                    let tiene_detalle = detalle_por_doc.contains_key(&key_doc);
                    let factura_original = if nota.factura_original.is_empty() { "No especificada" } else { &nota.factura_original };
                    let pdf_link = if !nota.archivo_pdf.is_empty() {
                        format!(" <a href='facturas_pdf/{}' target='_blank'>[Ver PDF]</a>", nota.archivo_pdf)
                    } else {
                        String::new()
                    };
                    html.push_str(&format!(
                        "<details class='documento'><summary>📝 Nota Crédito {} ({}) [{}] - Total: ${} (Subtotal: ${}, IVA {}: ${}) <span class='factura-original'>🔁 Anula factura: {}</span>{}</summary>",
                        nota.numero, nota.fecha, nota.nombre_zip, nota.total, nota.subtotal, nota.iva_porcentaje, nota.iva_valor, factura_original, pdf_link
                    ));
                    if tiene_detalle {
                        html.push_str("<div class='level3'><table class='devuelto-table'><thead><tr><th>Línea</th><th>Código</th><th>Descripción</th><th>Cantidad</th><th>Valor Unitario</th><th>Valor Total</th><th>IVA %</th><th>IVA $</th></tr></thead><tbody>");
                        for d in detalle_por_doc.get(&key_doc).unwrap() {
                            html.push_str(&format!(
                                "<tr class='devuelto'><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td></tr>",
                                d.linea, d.codigo_producto, d.descripcion, d.cantidad, d.valor_unitario, d.valor_total, d.iva_porcentaje, d.iva_valor
                            ));
                        }
                        html.push_str("</tbody></table></div>");
                    } else {
                        html.push_str("<p>No hay detalle de líneas disponible.</p>");
                    }
                    html.push_str("</details>");
                }
            }
            html.push_str("</div></details>");
        }
        html.push_str("</details>");
    }
    html.push_str("</div>");
    
    html.push_str(&format!(
        "<div class='footer'>Reporte generado el {}</div></div></body></html>",
        Local::now().format("%Y-%m-%d %H:%M:%S")
    ));
    std::fs::write(&filename, html)?;
    Ok(filename)
}
