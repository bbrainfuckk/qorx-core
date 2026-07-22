# Qorx local process protocol

The public integration boundary is deliberately smaller than an SDK.

1. Start `qorx-kernel serve <absolute-source-directory>` with stdin and stdout
   redirected to pipes.
2. Send a four-byte little-endian unsigned length followed by one UTF-8 query.
3. Read a four-byte little-endian unsigned length followed by one UTF-8
   `QORX-PROOF/1` response.
4. Repeat on the same process to keep the index warm. Close stdin to stop it.

Frames are limited to 1 MiB. Diagnostics go to stderr. The process opens local
files under the supplied directory and has no network protocol.

This byte framing is the language-neutral interface for Rust, Zig, C, HolyC,
and local agents. Bindings should implement these eight framing bytes directly
instead of copying kernel behavior.

