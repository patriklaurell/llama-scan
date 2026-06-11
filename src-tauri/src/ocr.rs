use swift_rs::{swift, SRString};

swift!(fn recognize_text(image_path: &SRString) -> SRString);

/// Extract text from an image using Apple Vision framework
pub fn extract_text(image_path: &str) -> Result<String, String> {
    let path: SRString = image_path.into();
    let result = unsafe { recognize_text(&path) };
    let text = result.as_str().to_string();

    if text.starts_with("ERROR:") {
        Err(text)
    } else {
        Ok(text)
    }
}

/// Tauri command: OCR a scanned page image
#[tauri::command]
pub fn ocr_image(image_path: String) -> Result<String, String> {
    println!("Running OCR on: {}", image_path);
    let text = extract_text(&image_path)?;
    let preview: String = text.chars().take(200).collect();
    println!("OCR result ({} chars): {}", text.chars().count(), preview);
    Ok(text)
}
