#[derive(Debug, Default, Clone)]
pub struct Factura {
    pub proveedor: String,
    pub nit: String,
    pub factura: String,
    pub fecha: String,
    pub cufe: String,
    pub total: String,
    pub email: String,
}
