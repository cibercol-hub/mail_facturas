use rust_xlsxwriter::*;
use anyhow::Result;

pub fn generar_excel() -> Result<()> {
    let mut workbook = Workbook::new();

    let worksheet = workbook.add_worksheet();

    worksheet.write_string(0, 0, "Proveedor")?;
    worksheet.write_string(0, 1, "NIT")?;
    worksheet.write_string(0, 2, "Factura")?;

    workbook.save("facturas.xlsx")?;

    Ok(())
}
