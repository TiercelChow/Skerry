# Security Policy

## Supported Versions

| Version | Supported |
| ------- | --------- |
| `1.x`   | Yes       |
| `< 1.0` | No        |

## Security Architecture & Local Boundaries

Skerry is designed as a **local-first personal knowledge engine**. Understanding its security boundaries helps keep your workspace safe:

1. **Loopback-Only by Default (`127.0.0.1:9876`)**
   - Skerry binds to `127.0.0.1` by default so only applications on your own machine can connect.
   - If you enable LAN access (via the desktop tray toggle *"允许局域网访问"*, `skerry config set server.host 0.0.0.0`, or `SKERRY__SERVER__HOST=0.0.0.0`), any device on the same network can reach your Skerry instance without login.
   - **Never expose Skerry directly to the public internet**, and avoid enabling LAN mode on untrusted public Wi-Fi networks (cafés, hotels, airports).

2. **Cross-Origin Protection (CORS)**
   - Skerry rejects cross-origin browser requests from external websites so visiting an untrusted web page cannot silently query local APIs or read local files.
   - Only same-origin requests, loopback origins (local development), and explicitly configured `SKERRY__SERVER__CORS_ORIGINS` origins are permitted.

3. **Original Books Stay Read-Only**
   - Registered Markdown folders, PDFs, and EPUBs remain in their original paths on disk and are never modified or relocated by Skerry.
   - Skerry's Knowledge MCP endpoint (`/v1/mcp/knowledge`) is strictly **read-only**. AI-generated Wiki drafts require explicit user import and manual review before publishing.

4. **Credentials & AI Model Keys**
   - Base features (Reader, Timeline, Tasks, Code Repo) run completely offline and require zero API keys.
   - AI model credentials and sessions are managed locally by the native `dsh` host (`0600` private files, no system keychain dependency). Never commit API keys, `*.db` files, or `model-credentials.json` to version control.

## Reporting a Vulnerability

If you discover a security vulnerability in Skerry:

1. **Please do NOT open a public GitHub issue** for exploitable vulnerabilities.
2. Report privately via [GitHub Security Advisories](https://github.com/TiercelChow/Skerry/security/advisories/new) on the `TiercelChow/Skerry` repository, or contact the maintainer directly via email (`tiercelchow@gmail.com`).
3. Include:
   - Affected version and operating system
   - Clear reproduction steps or proof of concept
   - Expected impact and any suggested remediation

We aim to acknowledge reports within **72 hours** and coordinate a fix and advisory before public disclosure.
