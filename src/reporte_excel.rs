use std::collections::HashMap;
use rust_xlsxwriter::{Workbook, Format, Color, FormatBorder};
use crate::reporte_models::{FacturaRow, NotaCreditoRow, ResumenCompradorCuatrimestre};

pub fn escribir_hoja_resumen_compradores(workbook: &mut Workbook, resumen: &[ResumenCompradorCuatrimestre]) -> Result<(), Box<dyn std::error::Error>> {
    let worksheet = workbook.add_worksheet();
    worksheet.set_name("Resumen_Compradores")?;
    let header_format = Format::new()
        .set_bold()
        .set_background_color(Color::RGB(0xDAE3F3))
        .set_border(FormatBorder::Thin);
    
    let headers = ["NIT Comprador", "Año", "Cuatrimestre", "Período", "Nº Facturas", "Subtotal", "IVA 19%", "IVA 5%", "Total IVA", "Total General"];
    for (col, header) in headers.iter().enumerate() {
        worksheet.write_string_with_format(0, col as u16, *header, &header_format)?;
    }
    for (row, item) in resumen.iter().enumerate() {
        let row_idx = (row + 1) as u32;
        worksheet.write_string(row_idx, 0, &item.comprador_nit)?;
        worksheet.write_string(row_idx, 1, &item.ano)?;
        worksheet.write_string(row_idx, 2, &item.cuatrimestre)?;
        worksheet.write_string(row_idx, 3, &item.periodo)?;
        worksheet.write_number(row_idx, 4, item.total_facturas as f64)?;
        worksheet.write_string(row_idx, 5, &item.total_subtotal)?;
        worksheet.write_string(row_idx, 6, &item.total_iva_19)?;
        worksheet.write_string(row_idx, 7, &item.total_iva_5)?;
        worksheet.write_string(row_idx, 8, &item.total_iva_general)?;
        worksheet.write_string(row_idx, 9, &item.total_general)?;
    }
    worksheet.autofilter(0, 0, resumen.len() as u32, 9)?;
    Ok(())
}

use crate::reporte_models::ResumenNotaCreditoCuatrimestre;

pub fn escribir_hoja_resumen_notas_comprador(workbook: &mut Workbook, resumen: &[ResumenNotaCreditoCuatrimestre]) -> Result<(), Box<dyn std::error::Error>> {
    let worksheet = workbook.add_worksheet();
    worksheet.set_name("Resumen_Notas_Comprador")?;
    let header_format = Format::new()
        .set_bold()
        .set_background_color(Color::RGB(0xDAE3F3))
        .set_border(FormatBorder::Thin);
    
    let headers = ["NIT Comprador", "Año", "Cuatrimestre", "Período", "Nº Notas", "Subtotal", "IVA 19%", "IVA 5%", "Total IVA", "Total General", "Facturas Asociadas"];
    for (col, header) in headers.iter().enumerate() {
        worksheet.write_string_with_format(0, col as u16, *header, &header_format)?;
    }
    for (row, item) in resumen.iter().enumerate() {
        let row_idx = (row + 1) as u32;
        worksheet.write_string(row_idx, 0, &item.comprador_nit)?;
        worksheet.write_string(row_idx, 1, &item.ano)?;
        worksheet.write_string(row_idx, 2, &item.cuatrimestre)?;
        worksheet.write_string(row_idx, 3, &item.periodo)?;
        worksheet.write_number(row_idx, 4, item.total_notas as f64)?;
        worksheet.write_string(row_idx, 5, &item.total_subtotal)?;
        worksheet.write_string(row_idx, 6, &item.total_iva_19)?;
        worksheet.write_string(row_idx, 7, &item.total_iva_5)?;
        worksheet.write_string(row_idx, 8, &item.total_iva_general)?;
        worksheet.write_string(row_idx, 9, &item.total_general)?;
        worksheet.write_string(row_idx, 10, &item.facturas_asociadas)?;
    }
    worksheet.autofilter(0, 0, resumen.len() as u32, 10)?;
    Ok(())
}

pub fn escribir_hoja_documentos(workbook: &mut Workbook, name: &str, headers: Vec<&str>, rows: Vec<Vec<String>>) -> Result<(), Box<dyn std::error::Error>> {
    let worksheet = workbook.add_worksheet();
    worksheet.set_name(name)?;
    let header_format = Format::new()
        .set_bold()
        .set_background_color(Color::RGB(0xDAE3F3))
        .set_border(FormatBorder::Thin);
    
    for (col, header) in headers.iter().enumerate() {
        worksheet.write_string_with_format(0, col as u16, *header, &header_format)?;
    }
    for (row_idx, row) in rows.iter().enumerate() {
        let r = (row_idx + 1) as u32;
        for (col_idx, val) in row.iter().enumerate() {
            worksheet.write_string(r, col_idx as u16, val)?;
        }
    }
    if !rows.is_empty() {
        worksheet.autofilter(0, 0, rows.len() as u32, (headers.len() - 1) as u16)?;
    }
    Ok(())
}

pub fn escribir_hoja_compradores(workbook: &mut Workbook, facturas: &[FacturaRow], notas: &[NotaCreditoRow]) -> Result<(), Box<dyn std::error::Error>> {
    let worksheet = workbook.add_worksheet();
    worksheet.set_name("Compradores")?;
    let header_format = Format::new()
        .set_bold()
        .set_background_color(Color::RGB(0xDAE3F3))
        .set_border(FormatBorder::Thin);
    let headers = ["NIT Comprador", "NIT Vendedor", "Vendedor", "Total Facturas", "Total Notas", "Total General"];
    for (col, header) in headers.iter().enumerate() {
        worksheet.write_string_with_format(0, col as u16, *header, &header_format)?;
    }

    let mut compradores_map: HashMap<(String, String, String), (f64, f64, f64)> = HashMap::new();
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
    for (row_idx, entry) in compradores_entries.iter().enumerate() {
        let ((comprador, vendedor_nit, vendedor_nombre), (facturas_total, notas_total, total_general)) = entry;
        let r = (row_idx + 1) as u32;
        worksheet.write_string(r, 0, comprador.as_str())?;
        worksheet.write_string(r, 1, vendedor_nit.as_str())?;
        worksheet.write_string(r, 2, vendedor_nombre.as_str())?;
        worksheet.write_string(r, 3, &format!("{:.2}", facturas_total))?;
        worksheet.write_string(r, 4, &format!("{:.2}", notas_total))?;
        worksheet.write_string(r, 5, &format!("{:.2}", total_general))?;
    }
    worksheet.autofilter(0, 0, compradores_entries.len() as u32, 5)?;
    Ok(())
}
