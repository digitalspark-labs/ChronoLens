# ChronoLens

ChronoLens is a working MVP for photographic provenance. It accepts an image upload, generates a SHA-256 fingerprint, stores a signed proof record locally, and lets later copies be verified against the original proof.

This repository currently ships a local-first implementation:

- Rust backend with `axum`
- Vanilla JavaScript frontend
- Persistent proof records stored under `data/proofs`
- Uploaded originals stored under `data/uploads`
- Verification by proof ID and file re-upload

## What It Does

When you upload an image, ChronoLens:

1. Calculates the file's SHA-256 hash.
2. Creates a proof record with a unique ID, capture timestamp, metadata, and an anchor hash.
3. Saves the proof as JSON on disk.
4. Saves the original uploaded file for archive/reference.

This is intentionally structured so Arweave, IPFS, or on-chain anchoring can be added later without rewriting the core flow.

## Run Locally

Requirements:

- Rust 1.94+ with Cargo

Start the app:

```bash
cargo run
```

Then open:

```text
http://127.0.0.1:3000
```

## API

`GET /api/health`
Returns service health and stored proof count.

`POST /api/proofs`
Accepts multipart form data with a `file` field and returns a proof record.

`GET /api/proofs/{id}`
Returns a previously stored proof record.

`POST /api/verify`
Accepts JSON:

```json
{
  "proof_id": "uuid",
  "sha256": "hex hash"
}
```

`POST /api/verify-upload`
Accepts multipart form data with:

- `proof_id`
- `file`

Returns whether the uploaded file matches the stored proof.

## Project Structure

```text
.
├── Cargo.toml
├── data
│   ├── proofs
│   └── uploads
├── src
│   ├── main.rs
│   └── proof.rs
└── static
    ├── app.js
    ├── index.html
    └── styles.css
```

## Notes

- `Cargo.lock` is ignored to keep the repository template-oriented. If you want deterministic application builds, commit it.
- Proof storage is local in this version. It is not yet anchoring to a public blockchain or decentralized storage network.
