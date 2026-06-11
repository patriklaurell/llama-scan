import { useState, useEffect, useRef } from "react";
import { invoke } from "@tauri-apps/api/core";
import { save, open } from "@tauri-apps/plugin-dialog";
import { homeDir, join, normalize } from "@tauri-apps/api/path";
import "./App.css";

const DEFAULT_NAMING_PROMPT = `Your task is to correctly name and file scanned documents according to a set of rules.
1. the name format MUST follow <date>_<sender>_<name>.pdf
2. If a issuance date or date of a letter is present it should be used as date. If no such date is present in the content todays date should be used
3. The date format MUST be YYYYMMDD
4. the sender is only relevant for letters and MUST be the name of the person or entity who sent the letter. If the document is not a letter do not include this part.
5. The name in the document file name MUST be a concise summary of the purpose of the document
Please apply these rules and output ONLY the filename that should be applied to the following document.`;

const DEFAULT_FOLDER_PROMPT = `Choose the best save location label for this document based on the content. Use one of the labels provided. If unsure, use empty string.`;

const SETTINGS_KEY = "scanner-app-settings";
const DEFAULT_ROOT_FOLDERS = ["~/Documents"];

interface Scanner {
  name: string;
  url: string;
  ip: string;
}

interface ScanPageResult {
  image_path: string;
  page_number: number;
  total_pages: number;
}

interface SaveResult {
  pdf_path: string;
  total_pages: number;
}

interface Settings {
  namingPrompt: string;
  folderPrompt: string;
  rootFolders: string[];
}

function loadSettings(): Settings {
  try {
    const stored = localStorage.getItem(SETTINGS_KEY);
    if (stored) {
      const parsed = JSON.parse(stored);
      return {
        namingPrompt: parsed.namingPrompt || DEFAULT_NAMING_PROMPT,
        folderPrompt: parsed.folderPrompt || DEFAULT_FOLDER_PROMPT,
        rootFolders: Array.isArray(parsed.rootFolders) && parsed.rootFolders.length > 0
          ? parsed.rootFolders
          : DEFAULT_ROOT_FOLDERS,
      };
    }
  } catch {}
  return {
    namingPrompt: DEFAULT_NAMING_PROMPT,
    folderPrompt: DEFAULT_FOLDER_PROMPT,
    rootFolders: DEFAULT_ROOT_FOLDERS,
  };
}

function saveSettings(settings: Settings) {
  localStorage.setItem(SETTINGS_KEY, JSON.stringify(settings));
}

type Page = "scan" | "settings";

function App() {
  const [currentPage, setCurrentPage] = useState<Page>("scan");
  const [settings, setSettings] = useState<Settings>(loadSettings);

  // Settings page state
  const [editingPrompt, setEditingPrompt] = useState(settings.namingPrompt);
  const [editingFolderPrompt, setEditingFolderPrompt] = useState(settings.folderPrompt);
  const [editingRootFoldersText, setEditingRootFoldersText] = useState(
    settings.rootFolders.join("\n")
  );

  // Scanner state
  const [scanners, setScanners] = useState<Scanner[]>([]);
  const [selectedScanner, setSelectedScanner] = useState<Scanner | null>(null);
  const [isDiscovering, setIsDiscovering] = useState(false);
  const [isScanning, setIsScanning] = useState(false);
  const [isSaving, setIsSaving] = useState(false);
  const [pages, setPages] = useState<string[]>([]);
  const [selectedPage, setSelectedPage] = useState<number>(0);
  const [error, setError] = useState<string | null>(null);
  const [statusMessage, setStatusMessage] = useState<string | null>(null);
  const [ocrText, setOcrText] = useState<string | null>(null);
  const [isOcrRunning, setIsOcrRunning] = useState(false);
  const [suggestedFilename, setSuggestedFilename] = useState<string | null>(null);
  const [suggestedFolder, setSuggestedFolder] = useState<string | null>(null);
  const [isNaming, setIsNaming] = useState(false);
  const [showOcrText, setShowOcrText] = useState(false);
  const [colorMode, setColorMode] = useState<"color" | "bw">("color");
  const isDiscoveringRef = useRef(false);
  const isScanningRef = useRef(false);

  useEffect(() => {
    setEditingPrompt(settings.namingPrompt);
    setEditingFolderPrompt(settings.folderPrompt);
    setEditingRootFoldersText(settings.rootFolders.join("\n"));
  }, [settings.namingPrompt, settings.folderPrompt, settings.rootFolders]);

  useEffect(() => {
    isDiscoveringRef.current = isDiscovering;
  }, [isDiscovering]);

  useEffect(() => {
    isScanningRef.current = isScanning;
  }, [isScanning]);

  useEffect(() => {
    let isMounted = true;

    async function autoDiscover() {
      if (!isMounted || isDiscoveringRef.current || isScanningRef.current) {
        return;
      }
      await discoverScanners();
    }

    autoDiscover();

    const interval = setInterval(() => {
      autoDiscover();
    }, 10000);

    const handleOnline = () => {
      autoDiscover();
    };

    const handleFocus = () => {
      autoDiscover();
    };

    window.addEventListener("online", handleOnline);
    window.addEventListener("focus", handleFocus);

    return () => {
      isMounted = false;
      clearInterval(interval);
      window.removeEventListener("online", handleOnline);
      window.removeEventListener("focus", handleFocus);
    };
  }, []);

  function handleSaveSettings() {
    const parsedRootFolders = editingRootFoldersText
      .split("\n")
      .map((line) => line.trim())
      .filter((line) => line.length > 0);

    const newSettings = {
      ...settings,
      namingPrompt: editingPrompt,
      folderPrompt: editingFolderPrompt,
      rootFolders: parsedRootFolders.length > 0 ? parsedRootFolders : DEFAULT_ROOT_FOLDERS,
    };
    setSettings(newSettings);
    saveSettings(newSettings);
    setCurrentPage("scan");
  }

  function handleResetPrompt() {
    setEditingPrompt(DEFAULT_NAMING_PROMPT);
    setEditingFolderPrompt(DEFAULT_FOLDER_PROMPT);
    setEditingRootFoldersText(DEFAULT_ROOT_FOLDERS.join("\n"));
  }

  async function discoverScanners() {
    setIsDiscovering(true);
    setError(null);
    try {
      const found = await invoke<Scanner[]>("discover_scanners");
      setScanners(found);
      if (found.length > 0) {
        setSelectedScanner(found[0]);
      }
    } catch (e) {
      setError(String(e));
    } finally {
      setIsDiscovering(false);
    }
  }

  async function startNewDocument() {
    setError(null);
    setPages([]);
    setSelectedPage(0);
    setOcrText(null);
    setSuggestedFilename(null);
    setSuggestedFolder(null);
    setShowOcrText(false);
    await invoke("start_scan_session");
    setStatusMessage("Session started. Ready to scan first page.");
  }

  async function runOcrAndSuggestName(imagePath: string) {
    setIsOcrRunning(true);
    setStatusMessage("Running OCR on first page...");
    try {
      const text = await invoke<string>("ocr_image", { imagePath });
      setOcrText(text);

      if (text.trim()) {
        setIsNaming(true);
        setStatusMessage("Asking AI for filename and folder suggestions...");
        try {
          const [filenameResult, folderResult] = await Promise.allSettled([
            invoke<string>("suggest_filename", {
              ocrText: text,
              namingPrompt: settings.namingPrompt,
            }),
            invoke<string>("suggest_folder", {
              ocrText: text,
              rootFolders: settings.rootFolders,
              folderPrompt: settings.folderPrompt,
            }),
          ]);

          if (filenameResult.status === "fulfilled") {
            setSuggestedFilename(filenameResult.value);
          } else {
            console.warn("Ollama naming failed:", filenameResult.reason);
            setSuggestedFilename(null);
          }

          if (folderResult.status === "fulfilled") {
            setSuggestedFolder(folderResult.value);
          } else {
            console.warn("Ollama folder failed:", folderResult.reason);
            setSuggestedFolder(null);
          }

          const filename =
            filenameResult.status === "fulfilled" ? filenameResult.value : null;
          const folder =
            folderResult.status === "fulfilled" ? folderResult.value : null;

          if (filename) {
            setStatusMessage(
              `Ready. Suggested name: "${filename}.pdf"${
                folder ? ` in "${folder}"` : ""
              }. Scan more pages or save.`
            );
          } else {
            setStatusMessage(
              "OCR complete. Could not suggest filename (is Ollama running?). Scan more pages or save."
            );
          }
        } catch (e) {
          console.warn("Ollama naming failed:", e);
          setSuggestedFilename(null);
          setSuggestedFolder(null);
          setStatusMessage(
            "OCR complete. Could not suggest filename (is Ollama running?). Scan more pages or save."
          );
        } finally {
          setIsNaming(false);
        }
      } else {
        setStatusMessage("OCR found no text. Scan more pages or save.");
      }
    } catch (e) {
      console.warn("OCR failed:", e);
      setOcrText(null);
      setStatusMessage("Page scanned. OCR failed. Scan more pages or save.");
    } finally {
      setIsOcrRunning(false);
    }
  }

  async function scanNextPage() {
    if (!selectedScanner) {
      setError("Please select a scanner first");
      return;
    }

    setIsScanning(true);
    setError(null);
    setStatusMessage("Scanning...");

    try {
      const result = await invoke<ScanPageResult>("scan_page", {
        scannerUrl: selectedScanner.url,
        settings: {
          resolution: 300,
          color_mode: colorMode === "bw" ? "Grayscale8" : "RGB24",
        },
      });

      setPages((prev) => [...prev, result.image_path]);
      setSelectedPage(result.page_number - 1);

      if (result.page_number === 1) {
        setStatusMessage("Page 1 scanned. Running OCR...");
        setIsScanning(false);
        await runOcrAndSuggestName(result.image_path);
        return;
      }

      setStatusMessage(
        `Page ${result.page_number} scanned. Place next page and click "Scan Next Page", or click "Save as PDF".`
      );
    } catch (e) {
      setError(String(e));
      setStatusMessage(null);
    } finally {
      setIsScanning(false);
    }
  }

  async function saveAsPdf() {
    if (pages.length === 0) {
      setError("No pages to save");
      return;
    }

    setIsSaving(true);
    setError(null);

    try {
      const defaultName = suggestedFilename
        ? `${suggestedFilename}.pdf`
        : "scanned_document.pdf";

      const rootFolders = settings.rootFolders;
      const normalizedLabel = suggestedFolder ? suggestedFolder.trim() : "";
      let rootFolder = rootFolders[0] || "";

      if (normalizedLabel) {
        const matchedRoot = rootFolders.find(
          (root) => root.split(/[/\\]+/).filter(Boolean).pop() === normalizedLabel
        );
        if (matchedRoot) {
          rootFolder = matchedRoot;
        }
      }

      let resolvedRoot = rootFolder;
      if (resolvedRoot.startsWith("~")) {
        const home = await homeDir();
        const withoutTilde = resolvedRoot.replace(/^~\/?/, "");
        resolvedRoot = await join(home, withoutTilde);
      }

      const folderParts = [resolvedRoot].filter(
        (part) => part && String(part).trim().length > 0
      );
      const targetDir = folderParts.length > 0 ? await join(...folderParts) : "";
      const joinedPath = targetDir ? await join(targetDir, defaultName) : defaultName;
      const defaultPath =
        typeof joinedPath === "string" ? await normalize(joinedPath) : joinedPath;

      const filePath = await save({
        defaultPath,
        filters: [{ name: "PDF", extensions: ["pdf"] }],
      });

      if (!filePath) {
        setIsSaving(false);
        return;
      }

      setStatusMessage("Generating PDF...");

      const result = await invoke<SaveResult>("save_as_pdf", {
        outputPath: filePath,
      });

      setStatusMessage(
        `PDF saved with ${result.total_pages} page${result.total_pages > 1 ? "s" : ""}: ${result.pdf_path}`
      );
    } catch (e) {
      setError(String(e));
      setStatusMessage(null);
    } finally {
      setIsSaving(false);
    }
  }

  if (currentPage === "settings") {
    return (
      <main className="container">
        <div className="nav-bar">
          <button className="nav-back" onClick={() => setCurrentPage("scan")}>
            Back
          </button>
          <h1>Settings</h1>
        </div>

        <div className="section settings-section">
          <h2>Naming Prompt</h2>
          <p className="settings-description">
            This prompt is sent to the local Ollama model along with the OCR text
            from the first scanned page. The model's response is used as the
            suggested filename.
          </p>
          <textarea
            className="prompt-editor"
            value={editingPrompt}
            onChange={(e) => setEditingPrompt(e.target.value)}
            rows={14}
          />
          <div className="button-row settings-buttons">
            <button onClick={handleSaveSettings}>Save</button>
            <button className="secondary" onClick={handleResetPrompt}>
              Reset to Default
            </button>
            <button className="secondary" onClick={() => setCurrentPage("scan")}>
              Cancel
            </button>
          </div>
        </div>

        <div className="section settings-section">
          <h2>Folder Prompt</h2>
          <p className="settings-description">
            This prompt is sent to the local Ollama model along with the OCR text
            and directory tree to choose the best folder.
          </p>
          <textarea
            className="prompt-editor"
            value={editingFolderPrompt}
            onChange={(e) => setEditingFolderPrompt(e.target.value)}
            rows={6}
          />
        </div>

        <div className="section settings-section">
          <h2>Root Folders</h2>
          <p className="settings-description">
            These folders are the only allowed save locations. The AI will pick
            one of them. Enter one per line.
          </p>
          <textarea
            className="prompt-editor"
            value={editingRootFoldersText}
            onChange={(e) => setEditingRootFoldersText(e.target.value)}
            rows={4}
          />
          <div className="button-row settings-buttons">
            <button
              className="secondary"
              onClick={async () => {
                const selected = await open({ directory: true });
                if (typeof selected === "string" && selected.trim()) {
                  setEditingRootFoldersText((prev) => {
                    const existing = prev
                      .split("\n")
                      .map((line) => line.trim())
                      .filter((line) => line.length > 0);
                    if (existing.includes(selected)) {
                      return prev;
                    }
                    return [...existing, selected].join("\n");
                  });
                }
              }}
            >
              Add Folder
            </button>
          </div>
        </div>
      </main>
    );
  }

  return (
    <main className="container">
      <div className="nav-bar">
        <h1>Scanner</h1>
        <button className="nav-settings" onClick={() => setCurrentPage("settings")}>
          Settings
        </button>
      </div>

      <div className="section">
        <h2>1. Find Scanner</h2>
        <button onClick={discoverScanners} disabled={isDiscovering}>
          {isDiscovering ? "Discovering..." : "Discover Scanners"}
        </button>

        {scanners.length > 0 && (
          <div className="scanner-list">
            <h3>Available Scanners:</h3>
            <select
              value={selectedScanner?.url || ""}
              onChange={(e) => {
                const scanner = scanners.find((s) => s.url === e.target.value);
                setSelectedScanner(scanner || null);
              }}
            >
              {scanners.map((scanner) => (
                <option key={scanner.url} value={scanner.url}>
                  {scanner.name} ({scanner.ip})
                </option>
              ))}
            </select>
          </div>
        )}
      </div>

      <div className="section">
        <h2>2. Scan Document</h2>
        <div className="color-toggle">
          <label>
            <input
              type="radio"
              name="colorMode"
              value="color"
              checked={colorMode === "color"}
              onChange={() => setColorMode("color")}
              disabled={isScanning}
            />
            Color
          </label>
          <label>
            <input
              type="radio"
              name="colorMode"
              value="bw"
              checked={colorMode === "bw"}
              onChange={() => setColorMode("bw")}
              disabled={isScanning}
            />
            Black & White
          </label>
        </div>
        <div className="button-row">
          {pages.length === 0 ? (
            <button
              onClick={async () => {
                await startNewDocument();
                await scanNextPage();
              }}
              disabled={!selectedScanner || isScanning}
            >
              {isScanning ? "Scanning..." : "Scan First Page"}
            </button>
          ) : (
            <>
              <button onClick={scanNextPage} disabled={!selectedScanner || isScanning || isOcrRunning || isNaming}>
                {isScanning ? "Scanning..." : "Scan Next Page"}
              </button>
              <button onClick={saveAsPdf} disabled={isScanning || isSaving || isOcrRunning || isNaming}>
                {isSaving ? "Saving..." : `Save as PDF (${pages.length} page${pages.length > 1 ? "s" : ""})`}
              </button>
              <button
                onClick={async () => {
                  await startNewDocument();
                  setStatusMessage("Session cleared. Ready to scan.");
                }}
                disabled={isScanning}
                className="secondary"
              >
                Start Over
              </button>
            </>
          )}
        </div>
      </div>

      {statusMessage && <div className="status">{statusMessage}</div>}

      {error && (
        <div className="error">
          <strong>Error:</strong> {error}
        </div>
      )}

      {ocrText && (
        <div className="section ocr-section">
          <div className="ocr-header" onClick={() => setShowOcrText(!showOcrText)}>
            <h3>
              OCR Text {showOcrText ? "▼" : "▶"}{" "}
              <span className="ocr-char-count">({ocrText.length} chars)</span>
            </h3>
          </div>
          {showOcrText && (
            <pre className="ocr-text">{ocrText}</pre>
          )}
        </div>
      )}

      {pages.length > 0 && (
        <div className="section">
          <h2>3. Pages ({pages.length})</h2>

          <div className="page-thumbnails">
            {pages.map((page, index) => (
              <div
                key={index}
                className={`thumbnail ${index === selectedPage ? "selected" : ""}`}
                onClick={() => setSelectedPage(index)}
              >
                <img
                  src={`asset://localhost/${page}`}
                  alt={`Page ${index + 1}`}
                />
                <span>Page {index + 1}</span>
              </div>
            ))}
          </div>

          <div className="image-preview">
            <img
              src={`asset://localhost/${pages[selectedPage]}`}
              alt={`Page ${selectedPage + 1}`}
              style={{ maxWidth: "100%", height: "auto" }}
            />
          </div>
        </div>
      )}
    </main>
  );
}

export default App;
