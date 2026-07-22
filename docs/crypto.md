# Authentication and Encryption

This page explains the login security path in plain terms.

## What it does

When a client joins a protected server, the server needs to check that the client has the right password and then switch the connection to an encrypted session.

## Why this exists

It prevents unauthenticated clients from joining and keeps the connection private after login.

## Main steps

1. The client asks to join.
2. The server sends an authentication request.
3. The client proves it knows the right password or join secret.
4. The server turns on encrypted traffic.
5. The game join continues on the encrypted channel.

## What you need to know as a user

- The standalone smoke path can skip full auth for development.
- The integrated host and the GUI-client path should use the real auth flow.
- If the login fails, the reason is usually a wrong password, wrong revision, or a mismatched protocol path.

## What to remember

This project does not invent a new crypto scheme.
It follows the OpenTTD/JGRPP-compatible login and encryption flow so ordinary clients can still connect when they are supposed to.

For implementation details, see the Rust crate `otc-crypto` and the upstream reference in `refs/OpenTTD/src/network/network_crypto.cpp`.
