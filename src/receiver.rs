//! The sound of live Wipper instances: a Wipper plugin in a DAW, or a program's
//! [`crate::AudioSender`]. Each instance writes planar `f32` blocks to a channel of its own
//! while a reader reads it.

use crate::{Error, ErrorKind, Result};
use ferritron_core::megalink::{MegaLink, Reader};
use std::time::Duration;
use wipper_protocol::{AudioHeader, HEADER_BYTES, TAG_AUDIO};

/// A Wipper instance whose sound can be received.
#[derive(Clone, Debug, PartialEq)]
pub struct Instance {
    pub key: u64,
    /// Its process (the DAW, or the program).
    pub pid: u32,
    pub sample_rate: f64,
    /// The DAW track's name, or the program's ("" when the host did not say).
    pub name: String,
}

/// The instances that are live now: their process runs a writer on their channel.
pub fn instances() -> Vec<Instance> {
    wipper_protocol::catalog::list()
        .into_iter()
        .filter(|e| e.namespace == wipper_protocol::NAMESPACE)
        .filter(|e| {
            MegaLink::join(&e.namespace, &e.channel)
                .is_ok_and(|link| link.has_writer(Duration::MAX))
        })
        .map(|e| Instance {
            key: e.key,
            pid: e.pid,
            sample_rate: e.sample_rate,
            name: e.name,
        })
        .collect()
}

/// One block as the instance sent it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Block<'a> {
    pub channels: usize,
    pub frames: usize,
    pub sample_rate: f64,
    /// The block's first sample, counted from the instance's first: a jump is a gap.
    pub position: u64,
    /// When the block was written (`ferritron_core::megalink::now_ns`).
    pub time_ns: u64,
    /// Planar: all of channel 0's samples, then channel 1's.
    pub samples: &'a [f32],
}

impl Block<'_> {
    pub fn channel(&self, index: usize) -> Option<&[f32]> {
        (index < self.channels)
            .then(|| &self.samples[index * self.frames..(index + 1) * self.frames])
    }
}

/// The reader of one instance's sound. Reading also tells the instance that someone listens:
/// a Wipper plugin sends nothing while nobody reads.
pub struct Receiver {
    reader: Reader,
    bytes: Vec<u8>,
    samples: Vec<f32>,
}

impl Receiver {
    pub fn open(key: u64) -> Result<Self> {
        let link = MegaLink::join(
            wipper_protocol::NAMESPACE,
            &wipper_protocol::audio_channel(key),
        )
        .map_err(|e| {
            Error::new(
                ErrorKind::NotFound,
                format!("no Wipper instance {key:016x}: {e}"),
            )
        })?;
        let reader = link.reader();
        let bytes = vec![0; reader.max_record()];
        Ok(Self {
            reader,
            bytes,
            samples: Vec::new(),
        })
    }

    /// The next block, or None when none is waiting. Records that are not sound, or malformed,
    /// are skipped.
    pub fn read(&mut self) -> Result<Option<Block<'_>>> {
        loop {
            let Some(record) = self
                .reader
                .read(&mut self.bytes)
                .map_err(|e| Error::new(ErrorKind::Io, e.to_string()))?
            else {
                return Ok(None);
            };
            let bytes = &self.bytes[..record.len];
            let Some(header) = AudioHeader::decode(bytes).filter(|_| record.tag == TAG_AUDIO)
            else {
                continue;
            };
            let payload = &bytes[HEADER_BYTES..];
            if header.channels == 0 || header.samples_bytes() != payload.len() {
                continue;
            }
            self.samples.clear();
            self.samples.extend(
                payload
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .map(|b| f32::from_le_bytes(*b)),
            );
            return Ok(Some(Block {
                channels: header.channels as usize,
                frames: header.frames as usize,
                sample_rate: header.sample_rate,
                position: header.position,
                time_ns: record.time_ns,
                samples: &self.samples,
            }));
        }
    }

    /// The most samples (all channels) one block can hold.
    pub fn max_samples(&self) -> usize {
        self.bytes.len().saturating_sub(HEADER_BYTES) / 4
    }

    /// Waits up to `timeout` for a block to read.
    pub fn wait(&self, timeout: Duration) -> bool {
        self.reader.wait(timeout)
    }

    /// Records lost because this reader fell a ring behind.
    pub fn lost_records(&self) -> u64 {
        self.reader.lost_records()
    }
}
