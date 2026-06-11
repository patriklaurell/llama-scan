use serde::{Deserialize, Serialize};
use std::sync::Mutex;
use std::time::Duration;
use tauri::State;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Scanner {
    pub name: String,
    pub url: String,
    pub ip: String,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct ScanSettings {
    pub resolution: u32,
    pub color_mode: String,
}

/// Holds the pages for the current multi-page scan session
pub struct ScanSession {
    pub pages: Mutex<Vec<String>>, // file paths to scanned page images
    pub session_dir: Mutex<Option<std::path::PathBuf>>,
}

impl ScanSession {
    pub fn new() -> Self {
        Self {
            pages: Mutex::new(Vec::new()),
            session_dir: Mutex::new(None),
        }
    }
}

#[derive(Debug, Serialize, Deserialize)]
pub struct ScanPageResult {
    pub image_path: String,
    pub page_number: usize,
    pub total_pages: usize,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct SaveResult {
    pub pdf_path: String,
    pub total_pages: usize,
}

/// Discover eSCL scanners on the network using mDNS
#[tauri::command]
pub async fn discover_scanners() -> Result<Vec<Scanner>, String> {
    use mdns_sd::{ServiceDaemon, ServiceEvent};

    let mdns = ServiceDaemon::new().map_err(|e| format!("Failed to create mDNS daemon: {}", e))?;

    let receiver = mdns
        .browse("_uscan._tcp.local.")
        .map_err(|e| format!("Failed to browse mDNS: {}", e))?;

    let mut scanners = Vec::new();
    let timeout = Duration::from_secs(3);
    let start = std::time::Instant::now();

    while start.elapsed() < timeout {
        if let Ok(event) = receiver.recv_timeout(Duration::from_millis(100)) {
            match event {
                ServiceEvent::ServiceResolved(info) => {
                    let addresses = info.get_addresses();

                    let addr = addresses
                        .iter()
                        .find(|a| a.is_ipv4())
                        .or_else(|| addresses.iter().next());

                    if let Some(addr) = addr {
                        let ip = addr.to_string();
                        let port = info.get_port();

                        let mut path = "/eSCL".to_string();
                        let properties = info.get_properties();
                        if let Some(rs) = properties.get("rs") {
                            let val = rs.val_str().to_string();
                            if val.starts_with('/') {
                                path = val;
                            } else {
                                path = format!("/{}", val);
                            }
                        }

                        let url = format!("http://{}:{}{}", ip, port, path);

                        scanners.push(Scanner {
                            name: info.get_hostname().trim_end_matches('.').to_string(),
                            url,
                            ip,
                        });
                    }
                }
                _ => {}
            }
        }
    }

    mdns.shutdown().ok();

    if scanners.is_empty() {
        Err("No scanners found on the network".to_string())
    } else {
        Ok(scanners)
    }
}

fn build_client() -> Result<reqwest::Client, String> {
    reqwest::Client::builder()
        .timeout(Duration::from_secs(60))
        .build()
        .map_err(|e| format!("Failed to create HTTP client: {}", e))
}

async fn wait_for_scanner_idle(client: &reqwest::Client, scanner_url: &str) -> Result<(), String> {
    let status_url = format!("{}/ScannerStatus", scanner_url);

    for attempt in 0..10 {
        let response = client
            .get(&status_url)
            .send()
            .await
            .map_err(|e| format!("Failed to get scanner status: {}", e))?;

        let body = response
            .text()
            .await
            .map_err(|e| format!("Failed to read status: {}", e))?;

        println!("Scanner status (attempt {}): {}", attempt, body);

        if body.contains("Idle") {
            return Ok(());
        }

        if body.contains("Processing") {
            tokio::time::sleep(Duration::from_secs(2)).await;
            continue;
        }

        tokio::time::sleep(Duration::from_secs(1)).await;
    }

    Err("Scanner did not become idle after waiting".to_string())
}

/// Scan a single page and add it to the current session
async fn scan_single_page(
    client: &reqwest::Client,
    scanner_url: &str,
    settings: &ScanSettings,
) -> Result<Vec<u8>, String> {
    let scan_settings_xml = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<scan:ScanSettings xmlns:pwg="http://www.pwg.org/schemas/2010/12/sm" xmlns:scan="http://schemas.hp.com/imaging/escl/2011/05/03" xmlns:escl="http://schemas.hp.com/imaging/escl/2011/05/03">
  <pwg:Version>2.63</pwg:Version>
  <scan:Intent>Document</scan:Intent>
  <pwg:ScanRegions>
    <pwg:ScanRegion>
      <pwg:XOffset>0</pwg:XOffset>
      <pwg:YOffset>0</pwg:YOffset>
      <pwg:Width>2480</pwg:Width>
      <pwg:Height>3508</pwg:Height>
      <pwg:ContentRegionUnits>escl:ThreeHundredthsOfInches</pwg:ContentRegionUnits>
    </pwg:ScanRegion>
  </pwg:ScanRegions>
  <pwg:InputSource>Platen</pwg:InputSource>
  <scan:ColorMode>{color_mode}</scan:ColorMode>
  <scan:XResolution>{res}</scan:XResolution>
  <scan:YResolution>{res}</scan:YResolution>
  <pwg:DocumentFormat>image/jpeg</pwg:DocumentFormat>
</scan:ScanSettings>"#,
        color_mode = settings.color_mode,
        res = settings.resolution
    );

    let scan_job_url = format!("{}/ScanJobs", scanner_url);
    println!("Posting scan job to: {}", scan_job_url);

    let mut job_location = String::new();
    let mut busy_retries = 0;
    for attempt in 0..5 {
        let response = client
            .post(&scan_job_url)
            .header("Content-Type", "text/xml")
            .body(scan_settings_xml.clone())
            .send()
            .await
            .map_err(|e| format!("Failed to create scan job: {}", e))?;

        let status = response.status();
        let headers = response.headers().clone();
        println!("Attempt {}: status={}", attempt, status);

        if status.as_u16() == 201 {
            job_location = headers
                .get("location")
                .and_then(|v| v.to_str().ok())
                .ok_or("No Location header in 201 response")?
                .to_string();
            println!("Scan job created: {}", job_location);
            break;
        } else if status.as_u16() == 409 {
            busy_retries += 1;
            println!("Scanner busy (409), retrying... ({} of 5)", busy_retries);
            tokio::time::sleep(Duration::from_secs(3)).await;
            continue;
        } else {
            let body = response.text().await.unwrap_or_default();
            return Err(format!("Scanner returned status {}: {}", status, body));
        }
    }

    if job_location.is_empty() {
        return Err("Scanner remained busy after multiple retries".to_string());
    }

    if busy_retries > 0 {
        println!("Scan job created after {} busy retries.", busy_retries);
    }

    // Download image (scanner may not complete the scan until NextDocument is requested)
    let document_url = format!("{}/NextDocument", job_location);
    let image_response = client
        .get(&document_url)
        .send()
        .await
        .map_err(|e| format!("Failed to download scan: {}", e))?;

    if !image_response.status().is_success() {
        let body = image_response.text().await.unwrap_or_default();
        return Err(format!("Failed to download scan: {}", body));
    }

    let image_data = image_response
        .bytes()
        .await
        .map_err(|e| format!("Failed to read image data: {}", e))?;

    println!("Downloaded {} bytes", image_data.len());

    Ok(image_data.to_vec())
}

/// Start a new scan session (clears previous pages)
#[tauri::command]
pub async fn start_scan_session(session: State<'_, ScanSession>) -> Result<(), String> {
    let mut pages = session.pages.lock().map_err(|e| e.to_string())?;
    pages.clear();
    let mut session_dir = session.session_dir.lock().map_err(|e| e.to_string())?;
    *session_dir = Some(create_session_dir()?);
    println!("Scan session started");
    Ok(())
}

/// Scan a page and add it to the current session
#[tauri::command]
pub async fn scan_page(
    scanner_url: String,
    settings: ScanSettings,
    session: State<'_, ScanSession>,
) -> Result<ScanPageResult, String> {
    let client = build_client()?;
    let image_data = scan_single_page(&client, &scanner_url, &settings).await?;

    // Save to temp file (unique per scan session to avoid cache collisions)
    let temp_dir = {
        let mut session_dir = session.session_dir.lock().map_err(|e| e.to_string())?;
        if session_dir.is_none() {
            *session_dir = Some(create_session_dir()?);
        }
        session_dir
            .as_ref()
            .ok_or_else(|| "Failed to initialize session directory".to_string())?
            .clone()
    };

    let page_number = {
        let pages = session.pages.lock().map_err(|e| e.to_string())?;
        pages.len() + 1
    };

    let image_path = temp_dir.join(format!("page_{}.jpg", page_number));
    std::fs::write(&image_path, &image_data)
        .map_err(|e| format!("Failed to save image: {}", e))?;

    let path_str = image_path.to_string_lossy().to_string();

    let total_pages = {
        let mut pages = session.pages.lock().map_err(|e| e.to_string())?;
        pages.push(path_str.clone());
        pages.len()
    };

    println!("Page {} saved to: {}", page_number, path_str);

    Ok(ScanPageResult {
        image_path: path_str,
        page_number,
        total_pages,
    })
}

fn create_session_dir() -> Result<std::path::PathBuf, String> {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_err(|e| format!("Failed to read system time: {}", e))?;
    let dir = std::env::temp_dir()
        .join("canon-scanner")
        .join(format!("session_{}_{}", now.as_secs(), now.subsec_nanos()));
    std::fs::create_dir_all(&dir).map_err(|e| format!("Failed to create temp dir: {}", e))?;
    Ok(dir)
}

/// Save all scanned pages as a PDF
#[tauri::command]
pub async fn save_as_pdf(
    output_path: String,
    session: State<'_, ScanSession>,
) -> Result<SaveResult, String> {
    let pages = session.pages.lock().map_err(|e| e.to_string())?;

    if pages.is_empty() {
        return Err("No pages to save".to_string());
    }

    println!("Saving {} pages as PDF to: {}", pages.len(), output_path);

    // Helper: load a JPEG page and add it to the PDF
    fn add_page_to_pdf(
        doc: &printpdf::PdfDocumentReference,
        page_path: &str,
        page_num: usize,
        is_first: bool,
        first_page_idx: Option<(printpdf::PdfPageIndex, printpdf::PdfLayerIndex)>,
    ) -> Result<(), String> {
        let img_data = std::fs::read(page_path)
            .map_err(|e| format!("Failed to read page {}: {}", page_num, e))?;

        // Decode only to get dimensions and detect grayscale
        let img = image::load_from_memory(&img_data)
            .map_err(|e| format!("Failed to decode page {}: {}", page_num, e))?;
        let (w_px, h_px) = (img.width(), img.height());
        let is_grayscale = matches!(img.color(), image::ColorType::L8 | image::ColorType::L16);

        let w_mm = (w_px as f32 / 300.0) * 25.4;
        let h_mm = (h_px as f32 / 300.0) * 25.4;

        let (page_idx, layer_idx) = if is_first {
            first_page_idx.unwrap()
        } else {
            doc.add_page(
                printpdf::Mm(w_mm),
                printpdf::Mm(h_mm),
                &format!("Page {}", page_num),
            )
        };

        // Embed original JPEG bytes with DCT filter (massive size reduction vs raw pixels)
        let color_space = if is_grayscale {
            printpdf::ColorSpace::Greyscale
        } else {
            printpdf::ColorSpace::Rgb
        };
        let pdf_image = printpdf::Image::from(printpdf::ImageXObject {
            width: printpdf::Px(w_px as usize),
            height: printpdf::Px(h_px as usize),
            color_space,
            bits_per_component: printpdf::ColorBits::Bit8,
            interpolate: true,
            image_data: img_data,
            image_filter: Some(printpdf::ImageFilter::DCT),
            clipping_bbox: None,
            smask: None,
        });

        let layer = doc.get_page(page_idx).get_layer(layer_idx);
        pdf_image.add_to_layer(
            layer,
            printpdf::ImageTransform {
                translate_x: Some(printpdf::Mm(0.0)),
                translate_y: Some(printpdf::Mm(0.0)),
                scale_x: Some(1.0),
                scale_y: Some(1.0),
                dpi: Some(300.0),
                ..Default::default()
            },
        );

        Ok(())
    }

    // Get first page dimensions to create the document
    let first_img = image::open(&pages[0])
        .map_err(|e| format!("Failed to open page 1: {}", e))?;
    let (w_px, h_px) = (first_img.width() as f32, first_img.height() as f32);
    let w_mm = (w_px / 300.0) * 25.4;
    let h_mm = (h_px / 300.0) * 25.4;

    let (doc, first_page_idx, first_layer_idx) = printpdf::PdfDocument::new(
        "Scanned Document",
        printpdf::Mm(w_mm),
        printpdf::Mm(h_mm),
        "Page 1",
    );

    for (i, page_path) in pages.iter().enumerate() {
        println!("Processing page {}...", i + 1);
        add_page_to_pdf(
            &doc,
            page_path,
            i + 1,
            i == 0,
            if i == 0 { Some((first_page_idx, first_layer_idx)) } else { None },
        )?;
    }

    let pdf_bytes = doc.save_to_bytes()
        .map_err(|e| format!("Failed to generate PDF: {}", e))?;

    std::fs::write(&output_path, &pdf_bytes)
        .map_err(|e| format!("Failed to write PDF: {}", e))?;

    let total_pages = pages.len();
    println!("PDF saved: {} ({} pages)", output_path, total_pages);

    Ok(SaveResult {
        pdf_path: output_path,
        total_pages,
    })
}

/// Get the current session page count
#[tauri::command]
pub fn get_session_pages(session: State<'_, ScanSession>) -> Result<Vec<String>, String> {
    let pages = session.pages.lock().map_err(|e| e.to_string())?;
    Ok(pages.clone())
}
