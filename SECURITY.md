# Security Policy

Security is a core design goal of **Bopfin Media Server**. Because media servers handle user credentials, local filesystem paths, and FFmpeg subprocess execution, we take every security report seriously.

## Supported Versions

| Version | Supported |
| :--- | :--- |
| `0.1.x` (latest) | Yes |
| `< 0.1.0` | No |

## Security Architecture

Bopfin enforces defense-in-depth defaults across the stack:

- **Password Hashing**: Argon2id with per-user cryptographic salts.
- **Session Management**: `HttpOnly`, `SameSite=Lax` cookies (`bopfin_session`) and Bearer tokens with strict role checks (`admin` vs `member`).
- **Jellyfin Compatibility API**: Separate credentials handling that never applies to `/api/v1` and ignores cookies. Users can only reach their own data, usernames are not listed publicly, artwork needs a session or an unguessable tag, and tokens in URLs are limited to `GET`/`HEAD` and redacted from logs.
- **Filesystem Sandboxing**: Canonicalized path verification prevents path traversal outside configured library roots.
- **Verified Binary Distribution**: [`install.sh`](install.sh) enforces mandatory SHA-256 checksum verification against release `SHA256SUMS` before extracting or installing any downloaded archive.
- **Hardened Service Runtime**: The provisioned `bopfin.service` systemd unit runs as a dedicated unprivileged `bopfin` user with `NoNewPrivileges=yes`, `ProtectSystem=strict`, `PrivateTmp=yes`, and write access restricted strictly to the configured data directory (`/var/lib/bopfin`).

## Reporting a Vulnerability

**Please do not report security vulnerabilities via public GitHub issues.**

Instead, please report them privately using GitHub Security Advisories:

1. Navigate to **https://github.com/DaniG2k/bopfin/security/advisories/new**
2. Provide a clear description of the issue, affected version, reproduction steps or proof-of-concept, and potential impact.

### Response Timeline

- **Acknowledgement**: Within 48 hours of receipt.
- **Triage & Assessment**: Within 5 business days, including severity classification and remediation plan.
- **Coordinated Disclosure**: We will work with you to release a patched version and publish an advisory before public disclosure.

Thank you for helping keep Bopfin and its users safe.
