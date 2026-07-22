//! Read immutable network-save snapshots from the patched JGRPP main-thread bridge.
//!
//! Enable the `native-jgrpp` feature only when linking against a JGRPP binary
//! built with `0002-otc-sim-snapshot-bridge.patch`.

use bytes::Bytes;
use std::sync::Arc;
use thiserror::Error;

/// An immutable JGRPP network-save snapshot and the frame which produced it.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct JgrppSnapshot {
    pub bytes: Bytes,
    pub frame: u64,
    pub generation: u64,
}

/// A failure while obtaining a self-consistent snapshot from the C ABI.
#[derive(Debug, Error, Eq, PartialEq)]
pub enum SnapshotReadError {
    #[error("snapshot read attempts must be greater than zero")]
    InvalidAttemptLimit,
    #[error("could not allocate {bytes} bytes for a JGRPP snapshot")]
    AllocationFailed { bytes: usize },
    #[error("snapshot copy returned {actual} bytes after a {expected}-byte size query")]
    InconsistentCopy { expected: usize, actual: usize },
    #[error("the JGRPP snapshot changed during every read attempt")]
    SnapshotChanged,
}

/// Internal boundary around the JGRPP snapshot C ABI.
/// Boundary around the JGRPP snapshot C ABI.
///
/// Keeping this trait small makes the native reader testable without linking a
/// JGRPP executable. Production callers should use [`JgrppSnapshotReader::native`].
pub trait SnapshotBridge: Send + Sync {
    fn request_snapshot(&self);
    fn snapshot_generation(&self) -> u64;
    fn snapshot_frame(&self) -> u64;
    fn snapshot_size(&self) -> usize;
    fn copy_snapshot(&self, destination: &mut [u8], generation: u64) -> usize;
    fn submit_raw_command(&self, client_id: u32, payload: &[u8]) -> bool;
}

/// Retry-safe reader for snapshots published by the patched JGRPP main thread.
pub struct JgrppSnapshotReader {
    bridge: Arc<dyn SnapshotBridge>,
}

impl JgrppSnapshotReader {
    /// Create a reader from a snapshot bridge implementation.
    ///
    /// This is primarily useful for embedding tests and alternate native hosts.
    pub fn from_bridge(bridge: Arc<dyn SnapshotBridge>) -> Self {
        Self { bridge }
    }

    /// Ask the JGRPP main thread to publish a fresh network-save snapshot.
    pub fn request_snapshot(&self) {
        self.bridge.request_snapshot();
    }

    /// Submit one raw JGRPP ClientCommand payload for main-thread execution.
    pub fn submit_raw_command(&self, client_id: u32, payload: &[u8]) -> bool {
        self.bridge.submit_raw_command(client_id, payload)
    }

    /// Request a new snapshot and poll until it advances beyond the prior generation.
    ///
    /// `None` means no new non-empty snapshot was published within `attempts` polls.
    pub fn request_and_read(
        &self,
        attempts: usize,
    ) -> Result<Option<JgrppSnapshot>, SnapshotReadError> {
        if attempts == 0 {
            return Err(SnapshotReadError::InvalidAttemptLimit);
        }

        let previous_generation = self.bridge.snapshot_generation();
        self.bridge.request_snapshot();

        for remaining_attempts in (1..=attempts).rev() {
            let generation = self.bridge.snapshot_generation();
            if generation != 0 && generation != previous_generation {
                return self.read_current(remaining_attempts);
            }
        }

        Ok(None)
    }

    /// Read the currently published snapshot without requesting a fresh one.
    ///
    /// `None` means the JGRPP bridge has not published a snapshot, or published
    /// an empty one.
    pub fn read_current(
        &self,
        attempts: usize,
    ) -> Result<Option<JgrppSnapshot>, SnapshotReadError> {
        if attempts == 0 {
            return Err(SnapshotReadError::InvalidAttemptLimit);
        }

        for _ in 0..attempts {
            let generation = self.bridge.snapshot_generation();
            if generation == 0 {
                return Ok(None);
            }

            let size = self.bridge.snapshot_size();
            if size == 0 {
                return Ok(None);
            }

            let mut bytes = Vec::new();
            bytes
                .try_reserve_exact(size)
                .map_err(|_| SnapshotReadError::AllocationFailed { bytes: size })?;
            bytes.resize(size, 0);

            let copied = self.bridge.copy_snapshot(&mut bytes, generation);
            if copied == 0 {
                continue;
            }
            if copied != size {
                return Err(SnapshotReadError::InconsistentCopy {
                    expected: size,
                    actual: copied,
                });
            }

            let frame = self.bridge.snapshot_frame();
            if self.bridge.snapshot_generation() == generation {
                return Ok(Some(JgrppSnapshot {
                    bytes: Bytes::from(bytes),
                    frame,
                    generation,
                }));
            }
        }

        Err(SnapshotReadError::SnapshotChanged)
    }

    #[cfg(test)]
    fn with_bridge(bridge: impl SnapshotBridge + 'static) -> Self {
        Self::from_bridge(Arc::new(bridge))
    }

    /// Create a reader backed by the native JGRPP C ABI.
    #[cfg(feature = "native-jgrpp")]
    pub fn native() -> Self {
        Self {
            bridge: Arc::new(NativeJgrppSnapshotBridge),
        }
    }
}

#[cfg(feature = "native-jgrpp")]
struct NativeJgrppSnapshotBridge;

#[cfg(feature = "native-jgrpp")]
impl SnapshotBridge for NativeJgrppSnapshotBridge {
    fn request_snapshot(&self) {
        unsafe { otc_jgrpp_request_snapshot() }
    }

    fn snapshot_generation(&self) -> u64 {
        unsafe { otc_jgrpp_snapshot_generation() }
    }

    fn snapshot_frame(&self) -> u64 {
        unsafe { otc_jgrpp_snapshot_frame() }
    }

    fn snapshot_size(&self) -> usize {
        unsafe { otc_jgrpp_snapshot_size() }
    }

    fn copy_snapshot(&self, destination: &mut [u8], generation: u64) -> usize {
        unsafe { otc_jgrpp_copy_snapshot(destination.as_mut_ptr(), destination.len(), generation) }
    }

    fn submit_raw_command(&self, client_id: u32, payload: &[u8]) -> bool {
        unsafe { otc_jgrpp_submit_raw_command(client_id, payload.as_ptr(), payload.len()) }
    }
}

#[cfg(feature = "native-jgrpp")]
extern "C" {
    fn otc_jgrpp_request_snapshot();
    fn otc_jgrpp_snapshot_generation() -> u64;
    fn otc_jgrpp_snapshot_frame() -> u64;
    fn otc_jgrpp_snapshot_size() -> usize;
    fn otc_jgrpp_copy_snapshot(destination: *mut u8, capacity: usize, generation: u64) -> usize;
    fn otc_jgrpp_submit_raw_command(client_id: u32, payload: *const u8, payload_len: usize)
        -> bool;
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::VecDeque;
    use std::sync::Mutex;

    struct FakeBridge {
        state: Mutex<FakeState>,
    }

    struct FakeState {
        generation: u64,
        frame: u64,
        bytes: Vec<u8>,
        copies: VecDeque<CopyAction>,
        requests: usize,
        submitted_commands: Vec<(u32, Vec<u8>)>,
    }

    enum CopyAction {
        Copy,
        PublishThenFail {
            generation: u64,
            frame: u64,
            bytes: Vec<u8>,
        },
    }

    impl FakeBridge {
        fn published(generation: u64, frame: u64, bytes: &[u8]) -> Self {
            Self {
                state: Mutex::new(FakeState {
                    generation,
                    frame,
                    bytes: bytes.to_vec(),
                    copies: VecDeque::new(),
                    requests: 0,
                    submitted_commands: Vec::new(),
                }),
            }
        }
    }

    impl SnapshotBridge for FakeBridge {
        fn request_snapshot(&self) {
            self.state.lock().unwrap().requests += 1;
        }

        fn snapshot_generation(&self) -> u64 {
            self.state.lock().unwrap().generation
        }

        fn snapshot_frame(&self) -> u64 {
            self.state.lock().unwrap().frame
        }

        fn snapshot_size(&self) -> usize {
            self.state.lock().unwrap().bytes.len()
        }

        fn copy_snapshot(&self, destination: &mut [u8], generation: u64) -> usize {
            let mut state = self.state.lock().unwrap();
            match state.copies.pop_front().unwrap_or(CopyAction::Copy) {
                CopyAction::Copy => {
                    if generation != state.generation || destination.len() < state.bytes.len() {
                        return 0;
                    }
                    let bytes = state.bytes.clone();
                    destination[..bytes.len()].copy_from_slice(&bytes);
                    bytes.len()
                }
                CopyAction::PublishThenFail {
                    generation,
                    frame,
                    bytes,
                } => {
                    state.generation = generation;
                    state.frame = frame;
                    state.bytes = bytes;
                    0
                }
            }
        }

        fn submit_raw_command(&self, client_id: u32, payload: &[u8]) -> bool {
            self.state
                .lock()
                .unwrap()
                .submitted_commands
                .push((client_id, payload.to_vec()));
            true
        }
    }

    #[test]
    fn returns_stable_snapshot_bytes_and_source_frame() {
        let bridge = FakeBridge::published(4, 987, b"savegame");
        let reader = JgrppSnapshotReader::with_bridge(bridge);

        let snapshot = reader.read_current(1).unwrap().unwrap();

        assert_eq!(snapshot.generation, 4);
        assert_eq!(snapshot.frame, 987);
        assert_eq!(snapshot.bytes, bytes::Bytes::from_static(b"savegame"));
    }

    #[test]
    fn retries_when_generation_changes_during_copy() {
        let bridge = FakeBridge::published(4, 100, b"stale");
        bridge
            .state
            .lock()
            .unwrap()
            .copies
            .push_back(CopyAction::PublishThenFail {
                generation: 5,
                frame: 101,
                bytes: b"fresh".to_vec(),
            });
        let reader = JgrppSnapshotReader::with_bridge(bridge);

        let snapshot = reader.read_current(2).unwrap().unwrap();

        assert_eq!(snapshot.generation, 5);
        assert_eq!(snapshot.frame, 101);
        assert_eq!(snapshot.bytes, bytes::Bytes::from_static(b"fresh"));
    }

    #[test]
    fn reports_none_for_unpublished_or_empty_snapshots() {
        let unpublished = JgrppSnapshotReader::with_bridge(FakeBridge::published(0, 0, b""));
        let empty = JgrppSnapshotReader::with_bridge(FakeBridge::published(6, 42, b""));

        assert!(unpublished.request_and_read(1).unwrap().is_none());
        assert!(empty.read_current(1).unwrap().is_none());
    }

    #[test]
    fn submits_raw_command_payload_to_bridge() {
        let bridge = Arc::new(FakeBridge::published(1, 2, b"snapshot"));
        let reader = JgrppSnapshotReader::from_bridge(bridge.clone());

        assert!(reader.submit_raw_command(77, b"raw-command"));

        let commands = &bridge.state.lock().unwrap().submitted_commands;
        assert_eq!(commands, &vec![(77, b"raw-command".to_vec())]);
    }
}
