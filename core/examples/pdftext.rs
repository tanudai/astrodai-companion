//! Trial: text out of a chart PDF. cargo run --release --example pdftext -- <file.pdf> <out.txt>
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let t = std::time::Instant::now();
    let text = pdf_extract::extract_text(&a[1]).expect("extract");
    std::fs::write(&a[2], &text).unwrap();
    eprintln!("{} chars in {:?}", text.len(), t.elapsed());
}
