use chrono::{NaiveDate, Datelike};
use roxmltree::{Document, Node};

pub fn obtener_cuatrimestre(fecha_str: &str) -> Option<(i32, String, String)> {
    let formatos = [
        "%Y-%m-%d",
        "%Y/%m/%d",
        "%d/%m/%Y",
        "%Y-%m-%dT%H:%M:%S",
        "%Y-%m-%d %H:%M:%S",
    ];
    let fecha_parseada = formatos.iter()
        .find_map(|&formato| NaiveDate::parse_from_str(fecha_str, formato).ok());
    if let Some(fecha) = fecha_parseada {
        let ano = fecha.year();
        let mes = fecha.month();
        let (cuatrimestre, periodo) = match mes {
            1..=4 => (1, "Ene 1 - Abr 30".to_string()),
            5..=8 => (2, "May 1 - Ago 31".to_string()),
            9..=12 => (3, "Sep 1 - Dic 31".to_string()),
            _ => return None,
        };
        Some((ano, format!("Cuatrimestre {}", cuatrimestre), periodo))
    } else {
        None
    }
}

pub fn calcular_porcentaje_iva(subtotal: f64, iva_valor: f64) -> String {
    if subtotal > 0.0 {
        let porcentaje = (iva_valor / subtotal) * 100.0;
        if (porcentaje - 19.0).abs() < 0.1 {
            return "19%".to_string();
        } else if (porcentaje - 5.0).abs() < 0.1 {
            return "5%".to_string();
        } else if porcentaje > 0.0 {
            return format!("{:.1}%", porcentaje);
        }
    }
    "0%".to_string()
}

pub fn extraer_documento_from_attached_document(xml: &str) -> Option<(String, String)> {
    if let Some(start) = xml.find("<![CDATA[") {
        if let Some(end) = xml.find(r"]]></cbc:Description>") {
            let cdata = &xml[start + 9..end];
            if cdata.contains("<Invoice") {
                return Some(("Invoice".to_string(), cdata.to_string()));
            } else if cdata.contains("<CreditNote") {
                return Some(("CreditNote".to_string(), cdata.to_string()));
            }
        }
    }
    if let Some(start) = xml.find("&lt;Invoice") {
        let mut decoded = xml[start..].to_string();
        decoded = decoded.replace("&lt;", "<");
        decoded = decoded.replace("&gt;", ">");
        decoded = decoded.replace("&amp;", "&");
        if let Some(end) = decoded.find("</Invoice>") {
            return Some(("Invoice".to_string(), decoded[..end + 10].to_string()));
        }
    }
    if let Some(start) = xml.find("&lt;CreditNote") {
        let mut decoded = xml[start..].to_string();
        decoded = decoded.replace("&lt;", "<");
        decoded = decoded.replace("&gt;", ">");
        decoded = decoded.replace("&amp;", "&");
        if let Some(end) = decoded.find("</CreditNote>") {
            return Some(("CreditNote".to_string(), decoded[..end + 13].to_string()));
        }
    }
    None
}

pub fn obtener_texto_del_nodo(node: &Node, tag_name: &str) -> String {
    node.descendants()
        .find(|n| n.has_tag_name(tag_name))
        .and_then(|n| n.text())
        .unwrap_or("N/A")
        .to_string()
}

pub fn obtener_texto_del_documento(doc: &Document, tag_name: &str) -> String {
    doc.descendants()
        .find(|n| n.has_tag_name(tag_name))
        .and_then(|n| n.text())
        .unwrap_or("N/A")
        .to_string()
}

pub fn obtener_nit(node: &Node) -> String {
    if let Some(nit) = node.descendants()
        .find(|n| n.has_tag_name("CompanyID"))
        .and_then(|n| n.text()) {
        if !nit.is_empty() && nit != "N/A" {
            return nit.to_string();
        }
    }
    if let Some(nit) = node.descendants()
        .find(|n| n.has_tag_name("PartyIdentification"))
        .and_then(|n| n.descendants().find(|c| c.has_tag_name("ID")))
        .and_then(|n| n.text()) {
        if !nit.is_empty() && nit != "N/A" {
            return nit.to_string();
        }
    }
    if let Some(nit) = node.descendants()
        .find(|n| n.has_tag_name("ID") && (n.attribute("schemeName") == Some("31") || n.attribute("schemeID") == Some("2")))
        .and_then(|n| n.text()) {
        if !nit.is_empty() && nit != "N/A" {
            return nit.to_string();
        }
    }
    if let Some(nit) = node.descendants()
        .find(|n| n.has_tag_name("ID") && n.text().map_or(false, |t| t.chars().all(|c| c.is_ascii_digit()) && t.len() >= 6 && t.len() <= 15))
        .and_then(|n| n.text()) {
        return nit.to_string();
    }
    "N/A".to_string()
}

pub fn obtener_nombre_completo(node: &Node) -> String {
    if let Some(nombre) = node.descendants()
        .find(|n| n.has_tag_name("RegistrationName"))
        .and_then(|n| n.text()) {
        return nombre.to_string();
    }
    if let Some(nombre) = node.descendants()
        .find(|n| n.has_tag_name("PartyName"))
        .and_then(|n| n.descendants().find(|c| c.has_tag_name("Name")))
        .and_then(|n| n.text()) {
        return nombre.to_string();
    }
    if let Some(nombre) = node.descendants()
        .find(|n| n.has_tag_name("Name"))
        .and_then(|n| n.text()) {
        return nombre.to_string();
    }
    "N/A".to_string()
}

pub fn es_xml_vacio(xml_content: &str) -> bool {
    let trimmed = xml_content.trim();
    if trimmed.len() < 20 {
        return true;
    }
    if trimmed.starts_with("<") && trimmed.contains("/>") {
        if let Some(tag_end) = trimmed.find('>') {
            let tag_content = &trimmed[..tag_end];
            if tag_content.ends_with("/>") || tag_content.contains("/>") {
                return true;
            }
        }
    }
    if !xml_content.contains("<Invoice") && 
       !xml_content.contains("<CreditNote") && 
       !xml_content.contains("<?xml") &&
       !xml_content.contains("<AttachedDocument") {
        return true;
    }
    false
}

pub fn formatear_numero(valor: &str) -> String {
    let cleaned: String = valor.chars()
        .filter(|c| c.is_ascii_digit() || *c == '.' || *c == '-')
        .collect();
    if let Ok(num) = cleaned.parse::<f64>() {
        return format!("{:.2}", num);
    }
    valor.to_string()
}

pub fn formatear_miles(num: f64) -> String {
    let s = format!("{:.0}", num.round());
    let mut result = String::new();
    let mut count = 0;
    
    let chars: Vec<char> = s.chars().collect();
    let is_negative = !chars.is_empty() && chars[0] == '-';
    let start_idx = if is_negative { 1 } else { 0 };

    for i in (start_idx..chars.len()).rev() {
        if count > 0 && count % 3 == 0 {
            result.push(',');
        }
        result.push(chars[i]);
        count += 1;
    }
    
    if is_negative {
        result.push('-');
    }
    
    result.chars().rev().collect()
}
