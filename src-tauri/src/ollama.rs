use serde::{Deserialize, Serialize};

use crate::filesystem;

#[derive(Debug, Serialize)]
struct OllamaRequest {
    model: String,
    prompt: String,
    stream: bool,
    format: serde_json::Value,
}

#[derive(Debug, Deserialize)]
struct OllamaResponse {
    response: String,
}

#[derive(Debug, Deserialize)]
struct FilenameResponse {
    filename: String,
}

fn sanitize_filename(raw: &str) -> String {
    raw.trim()
        .trim_matches('"')
        .trim_matches('\'')
        .trim_matches('`')
        .replace(".pdf", "")
        .replace(".PDF", "")
        .to_string()
}

fn sanitize_folder(raw: &str) -> String {
    let cleaned = raw
        .trim()
        .trim_matches('"')
        .trim_matches('\'')
        .trim_matches('`')
        .trim_start_matches("./")
        .trim_start_matches('/')
        .trim_start_matches('\\')
        .trim_matches('/')
        .trim_matches('\\')
        .to_string();

    if cleaned.is_empty() || cleaned.contains("..") || cleaned.starts_with('~') {
        return String::new();
    }

    cleaned
}

/// Ask Ollama to suggest a filename based on OCR text from the first page
#[tauri::command]
pub async fn suggest_filename(
    ocr_text: String,
    naming_prompt: String,
) -> Result<String, String> {
    if ocr_text.trim().is_empty() {
        return Ok("scanned_document".to_string());
    }

    // Truncate to first ~2000 chars to keep the prompt reasonable
    let text = if ocr_text.len() > 2000 {
        &ocr_text[..2000]
    } else {
        &ocr_text
    };

    // Document first, instruction last — models attend more to the end
    let prompt = format!(
        "<document>\n{}\n</document>\n\n{}\n\nRespond with JSON: {{\"filename\": \"your_suggested_filename\"}}",
        text, naming_prompt
    );

    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(60))
        .build()
        .map_err(|e| format!("Failed to create HTTP client: {}", e))?;

    // JSON schema to force structured output
    let format = serde_json::json!({
        "type": "object",
        "properties": {
            "filename": { "type": "string" }
        },
        "required": ["filename"]
    });

    let request = OllamaRequest {
        model: "llama3.1:8b".to_string(),
        prompt,
        stream: false,
        format,
    };

    let response = client
        .post("http://localhost:11434/api/generate")
        .json(&request)
        .send()
        .await
        .map_err(|e| format!("Failed to connect to Ollama (is it running?): {}", e))?;

    if !response.status().is_success() {
        let status = response.status();
        let body = response.text().await.unwrap_or_default();
        return Err(format!("Ollama returned status {}: {}", status, body));
    }

    let ollama_response: OllamaResponse = response
        .json()
        .await
        .map_err(|e| format!("Failed to parse Ollama response: {}", e))?;

    // Parse the JSON response to extract the filename
    let filename = match serde_json::from_str::<FilenameResponse>(&ollama_response.response) {
        Ok(parsed) => parsed.filename,
        Err(_) => {
            // Fallback: use the raw response cleaned up
            ollama_response.response.trim().to_string()
        }
    };

    let filename = sanitize_filename(&filename);

    if filename.is_empty() {
        Ok("scanned_document".to_string())
    } else {
        Ok(filename)
    }
}

#[derive(Debug, Deserialize)]
struct FolderResponse {
    folder: String,
}

/// Ask Ollama to suggest a folder (relative to root) based on OCR text.
#[tauri::command]
pub async fn suggest_folder(
    ocr_text: String,
    root_folders: Vec<String>,
    folder_prompt: String,
) -> Result<String, String> {
    if ocr_text.trim().is_empty() {
        return Ok(String::new());
    }

    // Truncate to first ~2000 chars to keep the prompt reasonable
    let text = if ocr_text.len() > 2000 {
        &ocr_text[..2000]
    } else {
        &ocr_text
    };

    let root_folders = if root_folders.is_empty() {
        vec!["~/Documents".to_string()]
    } else {
        root_folders
    };
    let allowed_roots = filesystem::directory_tree_for_prompt_multi(&root_folders)
        .unwrap_or_else(|_| "Unable to load allowed roots.".to_string());

    let prompt = format!(
        "<document>\n{}\n</document>\n\nAllowed save locations (label => path):\n{}\n\n{}\n\nRespond with JSON: {{\"folder\": \"label\"}}. Use empty string if none fit.",
        text,
        allowed_roots,
        folder_prompt
    );

    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(60))
        .build()
        .map_err(|e| format!("Failed to create HTTP client: {}", e))?;

    // JSON schema to force structured output
    let format = serde_json::json!({
        "type": "object",
        "properties": {
            "folder": { "type": "string" }
        },
        "required": ["folder"]
    });

    let request = OllamaRequest {
        model: "llama3.1:8b".to_string(),
        prompt,
        stream: false,
        format,
    };

    let response = client
        .post("http://localhost:11434/api/generate")
        .json(&request)
        .send()
        .await
        .map_err(|e| format!("Failed to connect to Ollama (is it running?): {}", e))?;

    if !response.status().is_success() {
        let status = response.status();
        let body = response.text().await.unwrap_or_default();
        return Err(format!("Ollama returned status {}: {}", status, body));
    }

    let ollama_response: OllamaResponse = response
        .json()
        .await
        .map_err(|e| format!("Failed to parse Ollama response: {}", e))?;

    let folder = match serde_json::from_str::<FolderResponse>(&ollama_response.response) {
        Ok(parsed) => parsed.folder,
        Err(_) => ollama_response.response.trim().to_string(),
    };

    Ok(sanitize_folder(&folder))
}
