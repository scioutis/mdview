# mdview

Read a markdown file from any device on your tailnet.

`mdview` renders one markdown file to styled HTML and serves it over HTTP,
printing a clickable URL you can open from your phone, laptop, or any other
tailnet device. Edits to the file show up on refresh — no rebuild, no reload.

## Usage

```sh
mdview notes/spec.md
```

```
mdview: serving notes/spec.md
Open: http://<machine>.<tailnet>.ts.net:<port>/
Press Ctrl-C to stop.
```

That's it. No flags, no config. Ctrl-C stops serving.

## What you get

- Clean, GitHub-ish typography with light/dark support (CSS embedded, no CDNs)
- Table of contents sidebar from h1–h3 headings, each entry anchor-linked
- GFM tables, strikethrough, and autolinks
- The file is re-read on every request, so edits appear on refresh

## How it works

- Binds only to the machine's **tailscale interface** on an ephemeral port,
  so the file is never exposed on LAN or other networks. If tailscale is
  unavailable, it falls back to loopback (`127.0.0.1`) and says so.
- Prints the MagicDNS URL when available, otherwise the tailscale IP.
- Serves only the one file: any other path gets a 404, and requests with an
  unexpected `Host` header are rejected (no DNS rebinding).
- Anyone on your tailnet can view the file while it runs — that is the
  intended audience. tailscale ACLs are the access control.

## Requirements

- Rust (edition 2024) to build
- [tailscale](https://tailscale.com) installed and connected, for the
  clickable URL (optional — degrades gracefully without it)

## Build

```sh
cargo build --release
./target/release/mdview <file.md>
```