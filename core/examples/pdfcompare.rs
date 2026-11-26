//! Trial: does the chart PDF, converted on the computer, give the same periods and sections
//! as the same chart's .md? cargo run --release --example pdfcompare -- <file.pdf> <file.md>
use companion_core::{chartfile, timing};

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let pdf = chartfile::from_pdf_text(&pdf_extract::extract_text(&a[1]).expect("extract"));
    let md = std::fs::read_to_string(&a[2]).unwrap();
    println!("id pdf {:?}", chartfile::file_id(&pdf));
    println!("id md  {:?}", chartfile::file_id(&md));
    let (pp, mp) = (timing::periods(&pdf), timing::periods(&md));
    println!("periods pdf {} md {} equal {}", pp.len(), mp.len(), pp == mp);
    if pp != mp { for (x, y) in pp.iter().zip(mp.iter()).filter(|(x, y)| x != y).take(3) { println!("  {x:?}\n  {y:?}"); } }
    let (ps, ms) = (chartfile::split(&pdf).unwrap(), chartfile::split(&md).unwrap());
    println!("sections pdf {} md {}", ps.sections.len(), ms.sections.len());
    println!("pdf names {:?}", ps.sections.iter().map(|s| &s.name).collect::<Vec<_>>());
    println!("pdf head has rules: {}", ps.head.contains("## Rules for working things out"));
    std::fs::write("/tmp/pdf-chart.md", &pdf).unwrap();
}
