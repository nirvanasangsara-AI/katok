# Security

katok reads a local KakaoTalk archive. Treat the data directory, auth cache,
exported transcripts, and decrypted attachments as private.

## Reporting a vulnerability

Use GitHub private vulnerability reporting on this repository (Security tab →
Report a vulnerability). Do not open a public issue, pull request, or commit
that includes exploit details, credentials, or conversation contents.

If the report itself contains personal data from a KakaoTalk archive, describe
the impact and the code path. Leave the messages out.

## What this repository stores

The archive file and vector store are created mode `0600`. Data directories
created by katok are mode `0700`. `semantic_dir` has to resolve inside the data
directory, and `wipe-index` will not delete a path outside it. CDN downloads
use HTTPS only, reject credentials, local names, and non-public addresses, do
not follow redirects, and omit signed query strings from errors.

katok persists `{user_id, uuid}` in its auth cache so it can reopen the local
database. It does not persist the SQLCipher key.

## Secrets in git

Do not commit `.env` files, private keys, registry tokens, auth caches, or
anything derived from a real KakaoTalk archive. CI runs `scripts/scan_secrets.py`
on the tree that would be published. `.gitleaks.toml` is the matching config
for a local gitleaks run. Neither check rewrites history.
