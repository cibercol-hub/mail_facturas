// src/parser.rs

use anyhow::Result;
use quick_xml::events::Event;
use quick_xml::Reader;

use crate::models::Factura;

pub fn parse_dian_xml(xml: &str) -> Result<Factura> {
    let mut reader = Reader::from_str(xml);

    let mut factura = Factura::default();

    let mut current_tag = String::new();

    loop {
        match reader.read_event() {
            Ok(Event::Start(ref e)) => {
                current_tag = String::from_utf8_lossy(e.name().as_ref()).to_string();
            }

            Ok(Event::Text(e)) => {
                let text = e.decode()?.to_string();

                match current_tag.as_str() {
                    // NIT
                    "cbc:CompanyID" => {
                        if factura.nit.is_empty() {
                            factura.nit = text;
                        }
                    }

                    // Razón social
                    "cbc:RegistrationName" => {
                        if factura.proveedor.is_empty() {
                            factura.proveedor = text;
                        }
                    }

                    // Número factura
                    "cbc:ID" => {
                        if factura.factura.is_empty() {
                            factura.factura = text;
                        }
                    }

                    // Fecha
                    "cbc:IssueDate" => {
                        factura.fecha = text;
                    }

                    // CUFE
                    "cbc:UUID" => {
                        factura.cufe = text;
                    }

                    // Total
                    "cbc:PayableAmount" => {
                        factura.total = text;
                    }

                    _ => {}
                }
            }

            Ok(Event::Eof) => break,

            Err(e) => {
                return Err(anyhow::anyhow!("XML Error: {:?}", e));
            }

            _ => {}
        }
    }

    Ok(factura)
}
