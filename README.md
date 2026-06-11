# llama-scan

A Tauri + React app that uses [Ollama](https://ollama.com/) for automatically naming scanned documents based on the document content. Model choice and custom prompt can be configured on the Settings page.

Communication with the scanner is done over the local WiFi using the eSCL protocol.

## Quick Start

### Prerequisites

- macOS 12.0+ (Monterey or later)
- eSCL-compatible scanner
- Node.js 20+
- Rust 1.70+

### Installation

```bash
# Install dependencies
npm install

# Run in development mode
npm run tauri dev
```

## Architecture

- **Frontend**: React 18 + TypeScript + Vite
- **Backend**: Rust + Tauri v2
- **Scanner Protocol**: eSCL (AirScan) over HTTP
- **Discovery**: mDNS/DNS-SD

## Supported Scanners

Any scanner that supports the eSCL (AirScan) protocol.

## Development

```bash
# Run dev server (hot reload)
npm run tauri dev

# Build production app
npm run tauri build

# Type checking
npm run type-check
```

## Project Structure

```
scanner-app/
├── src/                  # React frontend
│   ├── App.tsx          # Main UI
│   └── App.css          # Styles
├── src-tauri/           # Rust backend
│   ├── src/
│   │   ├── lib.rs       # Tauri setup
│   │   └── scanner.rs   # Scanner logic
│   └── Cargo.toml
└── PLAN.md              # Full roadmap
```

### Scanner Discovery

Uses mDNS/DNS-SD to find scanners advertising the `_uscan._tcp` service on the local network.

## Credits

Built with:
- [Tauri](https://tauri.app/) - Desktop app framework
- [React](https://react.dev/) - UI library
- [mdns-sd](https://github.com/keepsimple1/mdns-sd) - mDNS discovery
- [reqwest](https://github.com/seanmonstar/reqwest) - HTTP client

Inspired by the excellent reverse-engineering work of the SANE project.
