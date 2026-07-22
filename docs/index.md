---
layout: home
title: OpenTTD Cluster
description: High-performance OpenTTD/JGRPP multiplayer server runtime.
hero:
  name: OpenTTD Cluster
  text: JGRPP multiplayer, rebuilt for server-side performance
  tagline: A Rust server runtime built around the current JGRPP multiplayer baseline, with better observability, cleaner operations, and room for future cluster scaling without rewriting the game rules first.
  image:
    src: /otc-mark.svg
    alt: OpenTTD Cluster mark
  actions:
    - theme: brand
      text: Download
      link: /download
    - theme: alt
      text: Get Started
      link: /getting-started
    - theme: alt
      text: Track JGRPP Upstream
      link: /jgrpp-upstream
features:
  - title: Built around current JGRPP
    details: The integration is maintained against current JGRPP releases. The historical 0.73.0 patches are a baseline, not the project ceiling.
  - title: Rust-owned server runtime
    details: Network sessions, admin access, metrics, storage, and orchestration live in Rust while JGRPP remains authoritative for simulation.
  - title: Download-first docs
    details: Operators get one page for release assets and source archives, then focused guides for running, linking, and validating the host.
  - title: Patch workflow for maintainers
    details: The docs include a repeatable process for rebasing OTC integration patches onto the latest JGRPP upstream.
---

## What This Project Does

OpenTTD Cluster is for multiplayer server performance work around OpenTTD/JGRPP. It keeps the real game simulation in JGRPP and moves the server-facing runtime into Rust, where networking, admin operations, metrics, storage, and later cluster coordination are easier to test and evolve.

The docs are organized for three audiences:

- operators who need [downloads](/download) and a short [start guide](/getting-started);
- players and packagers who need the [JGRPP client guide](/jgrpp-otc-client);
- maintainers who need the [architecture](/architecture), [protocol reference](/protocol-game), and [JGRPP upstream merge workflow](/jgrpp-upstream).
