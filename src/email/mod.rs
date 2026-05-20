pub mod gmail_provider;
pub mod imap_provider;

use anyhow::Result;
use async_trait::async_trait;

pub struct AdjuntoZip {
    pub nombre_archivo: String,
    pub datos: Vec<u8>,
}

#[async_trait]
pub trait EmailProvider: Send + Sync {
    async fn conectar(&mut self) -> Result<()>;
    fn obtener_cuenta(&self) -> String;
    async fn obtener_mensajes_ids(&mut self) -> Result<Vec<String>>;
    async fn descargar_zips_mensaje(&mut self, id: &str) -> Result<Vec<AdjuntoZip>>;
}

pub fn obtener_fecha_corte() -> (String, String) {
    use chrono::{Datelike, Local};
    let now = Local::now();
    let current_year = now.year() as i32;
    let current_c = match now.month() { 1..=4 => 1, 5..=8 => 2, _ => 3 };
    
    // Si queremos los dos últimos completados más el actual, restamos 2.
    // Ejemplo: Si estamos en C=2 de 2026 (abs=6079).
    // Queremos incluir C=1 de 2026 (abs=6078) y C=3 de 2025 (abs=6077).
    let target_abs = (current_year * 3 + current_c - 1) - 2;
    let target_year = target_abs / 3;
    let target_c = (target_abs % 3) + 1;
    let start_month = (target_c - 1) * 4 + 1;
    
    let month_names = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    let imap_date = format!("01-{}-{}", month_names[(start_month - 1) as usize], target_year);
    let gmail_date = format!("{}/{:02}/01", target_year, start_month);
    
    (imap_date, gmail_date)
}
