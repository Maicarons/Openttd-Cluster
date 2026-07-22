//! Command bus: queue client commands and bind them to simulation frames.
//! Mirrors the role of network_command.cpp without executing DoCommand (C++ does that).

use serde::{Deserialize, Serialize};
use std::collections::VecDeque;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CommandPacket {
    pub raw_payload: Vec<u8>,
    pub company: u8,
    pub cmd: u32,
    pub p1: u32,
    pub p2: u32,
    pub data: Vec<u8>,
    pub frame: u32,
    pub callback: u32,
    pub client_id: u32,
}

#[derive(Debug, Default)]
pub struct CommandBus {
    pending: VecDeque<CommandPacket>,
    outgoing: VecDeque<CommandPacket>,
}

impl CommandBus {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn push_from_client(&mut self, mut cmd: CommandPacket, frame: u32) {
        cmd.frame = frame;
        self.pending.push_back(cmd);
    }

    /// Drain pending into outgoing for broadcast at `frame`.
    pub fn commit_frame(&mut self, frame: u32) -> Vec<CommandPacket> {
        let mut batch = Vec::new();
        while let Some(mut cmd) = self.pending.pop_front() {
            cmd.frame = frame;
            batch.push(cmd.clone());
            self.outgoing.push_back(cmd);
        }
        batch
    }

    pub fn take_outgoing(&mut self) -> Vec<CommandPacket> {
        self.outgoing.drain(..).collect()
    }

    pub fn pending_len(&self) -> usize {
        self.pending.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn commit_binds_frame() {
        let mut bus = CommandBus::new();
        bus.push_from_client(
            CommandPacket {
                raw_payload: vec![],
                company: 1,
                cmd: 10,
                p1: 0,
                p2: 0,
                data: vec![],
                frame: 0,
                callback: 0,
                client_id: 2,
            },
            0,
        );
        let batch = bus.commit_frame(42);
        assert_eq!(batch.len(), 1);
        assert_eq!(batch[0].frame, 42);
    }
}
