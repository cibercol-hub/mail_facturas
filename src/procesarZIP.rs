use std::fs::File;
use zip::ZipArchive;

let file = File::open("factura.zip")?;
let mut archive = ZipArchive::new(file)?;

for i in 0..archive.len() {
    let mut file = archive.by_index(i)?;

    println!("{}", file.name());
}
