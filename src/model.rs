use serde::{Deserialize, Serialize};

#[derive(Debug, Serialize, Deserialize)]
pub struct Factura {
    pub proveedor: String,
    pub nit: String,
    pub factura: String,
    pub fecha: String,
    pub cufe: String,
    pub email: String,
}
