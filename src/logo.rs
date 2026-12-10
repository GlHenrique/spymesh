//! Logo do SpyMesh embutida no executável (ícone da janela e tela inicial).

/// PNG 256×256 gerado de `assets/SpyMesh_brand_assets/spymesh-icon.svg`.
const ICON_256: &[u8] = include_bytes!("../assets/icon-256.png");

/// Pixels RGBA (não pré-multiplicados) da logo: (largura, altura, rgba).
pub fn rgba() -> (u32, u32, Vec<u8>) {
    let mut decoder = png::Decoder::new(std::io::Cursor::new(ICON_256));
    decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::ALPHA);
    let mut reader = decoder.read_info().expect("logo embutida é um PNG válido");
    let mut buf = vec![0; reader.output_buffer_size().expect("tamanho da logo")];
    let info = reader.next_frame(&mut buf).expect("logo embutida é um PNG válido");
    buf.truncate(info.buffer_size());
    (info.width, info.height, buf)
}
