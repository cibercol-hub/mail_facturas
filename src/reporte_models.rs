use serde::Serialize;

#[derive(Serialize, Clone)]
pub struct FacturaRow {
    pub serial: u32,
    pub nombre_zip: String,
    pub archivo_xml: String,
    pub archivo_pdf: String,
    pub tipo_documento: String,
    pub numero: String,
    pub fecha: String,
    pub vendedor_nombre: String,
    pub vendedor_nit: String,
    pub vendedor_direccion: String,
    pub vendedor_telefono: String,
    pub vendedor_email: String,
    pub comprador_nit: String,
    pub subtotal: String,
    pub iva_porcentaje: String,
    pub iva_valor: String,
    pub total: String,
    pub cufe_cude: String,
    pub estado: String,
    pub procesado: String,
}

#[derive(Serialize, Clone)]
pub struct NotaCreditoRow {
    pub serial: u32,
    pub nombre_zip: String,
    pub archivo_xml: String,
    pub archivo_pdf: String,
    pub tipo_documento: String,
    pub numero: String,
    pub fecha: String,
    pub vendedor_nombre: String,
    pub vendedor_nit: String,
    pub vendedor_direccion: String,
    pub vendedor_telefono: String,
    pub vendedor_email: String,
    pub comprador_nit: String,
    pub subtotal: String,
    pub iva_porcentaje: String,
    pub iva_valor: String,
    pub total: String,
    pub cufe_cude: String,
    pub estado: String,
    pub procesado: String,
    pub factura_original: String,
}

#[derive(Serialize, Clone)]
pub struct DetalleRow {
    pub serial_factura: u32,
    pub nombre_zip: String,
    pub archivo_pdf: String,
    pub numero_factura: String,
    pub comprador_nit: String,
    pub vendedor_nit: String,
    pub tipo_documento: String,
    pub linea: String,
    pub codigo_producto: String,
    pub descripcion: String,
    pub cantidad: String,
    pub valor_unitario: String,
    pub valor_total: String,
    pub iva_porcentaje: String,
    pub iva_valor: String,
    pub factura_original: String,
    pub nota_credito_numero: String,
}

#[derive(Serialize)]
pub struct ResumenCompradorCuatrimestre {
    pub comprador_nit: String,
    pub ano: String,
    pub cuatrimestre: String,
    pub periodo: String,
    pub total_facturas: u32,
    pub total_subtotal: String,
    pub total_iva_19: String,
    pub total_iva_5: String,
    pub total_iva_general: String,
    pub total_general: String,
}

#[derive(Serialize)]
pub struct ResumenNotaCreditoCuatrimestre {
    pub comprador_nit: String,
    pub ano: String,
    pub cuatrimestre: String,
    pub periodo: String,
    pub total_notas: u32,
    pub total_subtotal: String,
    pub total_iva_19: String,
    pub total_iva_5: String,
    pub total_iva_general: String,
    pub total_general: String,
    pub facturas_asociadas: String,
}
