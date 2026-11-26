//! Buyers receive the chart as a PDF only (owner, 26 Nov 2026); the app converts it on the computer.
//! small.pdf is small.md (cut from the public sample) printed with the pipeline's own HTML.
use companion_core::{chartfile, timing};

const PDF: &[u8] = include_bytes!("fixtures/small.pdf");
const MD: &str = include_str!("fixtures/small.md");

#[test]
fn the_pdf_gives_the_same_id_key_periods_and_sections_as_its_markdown() {
    let text = chartfile::from_pdf(PDF).unwrap();
    let (a, b) = (chartfile::file_id(&text).unwrap(), chartfile::file_id(MD).unwrap());
    assert_eq!(a, b);
    assert_eq!(a.key.as_deref(), Some("ABCDE0123456789FGHJKMNPQRS"));
    let (pp, mp) = (timing::periods(&text), timing::periods(MD));
    assert!(!mp.is_empty());
    assert_eq!(pp, mp, "periods read from the PDF match the markdown");
    let (ps, ms) = (chartfile::split(&text).unwrap(), chartfile::split(MD).unwrap());
    assert_eq!(ps.sections.iter().map(|s| &s.name).collect::<Vec<_>>(), ms.sections.iter().map(|s| &s.name).collect::<Vec<_>>());
    assert!(ps.head.contains("## Rules for working things out"));
    assert_eq!(chartfile::from_pdf(PDF).unwrap(), text, "conversion is repeatable, so an unchanged PDF is never a correction");
}

#[test]
fn files_that_are_not_chart_pdfs_are_refused() {
    assert!(chartfile::from_pdf(b"not a pdf").is_err());
    assert!(chartfile::from_pdf(b"%PDF-1.7 broken").is_err());
}
