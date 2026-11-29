//! Local OCR quality check: `cargo run -p omoide-windows --example ocr_spike -- sample.png`.
//! Uses only Windows.Media.Ocr and prints recognized text to stdout.

use omoide_core::OcrEngine;
use omoide_windows::WindowsOcrEngine;

fn main() {
    let Some(path) = std::env::args().nth(1) else {
        eprintln!("usage: ocr_spike <png>");
        std::process::exit(2);
    };
    let image = image::open(path).expect("readable image").to_rgba8();
    match WindowsOcrEngine.recognize(&image) {
        Ok(text) => println!("{text}"),
        Err(error) => {
            eprintln!("ocr failed: {error}");
            std::process::exit(1);
        }
    }
}
