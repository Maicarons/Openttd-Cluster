# Current Status

This page is a plain-language status summary. It is not a developer notebook.

## Already working

- Standalone OTC server for protocol development.
- Current verified JGRPP host build that links the Rust runtime into the game executable.
- Native JGRPP server port still works in the same process.
- OTC game and admin ports are exposed from the same integrated executable.
- Automated smoke tests cover the standalone path and the integrated host-link path.

## Still needs manual checking

- A real GUI client should connect to the patched host.
- The client should load a map, send at least one in-game command, disconnect, and reconnect.
- Cluster behaviour is designed but not yet the final production story.

## Where to look next

- [Getting Started](./getting-started)
- [JGRPP Client Guide](./jgrpp-otc-client)
- [Architecture](./architecture)
- [Linking](./linking)
