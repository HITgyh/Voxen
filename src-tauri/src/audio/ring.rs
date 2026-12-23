//! Bounded in-memory raw audio ring buffer.
//!
//! The capture thread only ever calls `try_push` (never waits on processing or
//! ASR). If the processing thread falls behind and the ring is full, the oldest
//! packets are discarded and counted explicitly. The processing thread tracks
//! the absolute frame position of each packet, so dropped ranges are detected
//! and reported as timeline gaps instead of being silently spliced together.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

use serde::{Deserialize, Serialize};

pub const DEFAULT_RING_SECONDS: u64 = 30;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RawAudioPacket {
    /// Monotonic packet sequence number assigned by the capture thread (starts at 1).
    pub sequence: u64,
    /// Absolute source frame index of the first frame in this packet.
    pub start_frame: u64,
    /// Number of interleaved source frames in `data`.
    pub frames: u32,
    /// Wall-clock time (ms since Unix epoch) when the capture thread received this packet.
    pub received_at_ms: u64,
    /// Raw interleaved bytes in the capture format (48 kHz stereo PCM16 in production).
    pub data: Vec<u8>,
    /// WASAPI reported AUDCLNT_BUFFERFLAGS_SILENT; `data` has been zero-filled by capture.
    pub silent: bool,
    /// WASAPI reported AUDCLNT_BUFFERFLAGS_DATA_DISCONTINUITY.
    pub discontinuity: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "camelCase")]
pub struct RingStats {
    pub capacity_frames: u64,
    pub frame_rate: u32,
    pub buffered_frames: u64,
    pub backlog_ms: u64,
    pub peak_buffered_frames: u64,
    pub total_pushed_frames: u64,
    pub total_popped_frames: u64,
    pub pushed_packets: u64,
    pub popped_packets: u64,
    pub dropped_frames: u64,
    pub dropped_packets: u64,
    pub overflow_events: u64,
    /// Packets dropped because `try_push` could not acquire the state lock in
    /// time (keeps the capture thread strictly non-blocking).
    pub contention_drops: u64,
    pub contention_dropped_frames: u64,
    pub contention_events: u64,
}

struct RingState {
    queue: VecDeque<RawAudioPacket>,
    buffered_frames: u64,
    peak_buffered_frames: u64,
    total_pushed_frames: u64,
    total_popped_frames: u64,
    pushed_packets: u64,
    popped_packets: u64,
    dropped_frames: u64,
    dropped_packets: u64,
    overflow_events: u64,
    closed: bool,
}

struct ContentionCounters {
    drops: AtomicU64,
    dropped_frames: AtomicU64,
    events: AtomicU64,
}

struct RingInner {
    state: Mutex<RingState>,
    available: Condvar,
    capacity_frames: u64,
    frame_rate: u32,
    contention: ContentionCounters,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PushOutcome {
    Accepted {
        dropped_old_frames: u64,
        overflow: bool,
    },
    /// The state lock was held by the consumer; the packet was dropped without
    /// blocking the capture thread.
    ContendedDrop,
    /// The packet alone exceeds the ring capacity or the ring is closed.
    Rejected,
}

#[derive(Debug)]
pub enum PopResult {
    Packet(RawAudioPacket),
    Timeout,
    Closed,
}

pub struct AudioRingProducer {
    inner: Arc<RingInner>,
}

pub struct AudioRingConsumer {
    inner: Arc<RingInner>,
}

/// Create a bounded ring holding `seconds` of audio at `frame_rate` frames/second.
pub fn bounded_audio_ring(frame_rate: u32, seconds: u64) -> (AudioRingProducer, AudioRingConsumer) {
    let capacity_frames = (frame_rate as u64).saturating_mul(seconds.max(1));
    let inner = Arc::new(RingInner {
        state: Mutex::new(RingState {
            queue: VecDeque::new(),
            buffered_frames: 0,
            peak_buffered_frames: 0,
            total_pushed_frames: 0,
            total_popped_frames: 0,
            pushed_packets: 0,
            popped_packets: 0,
            dropped_frames: 0,
            dropped_packets: 0,
            overflow_events: 0,
            closed: false,
        }),
        available: Condvar::new(),
        capacity_frames,
        frame_rate,
        contention: ContentionCounters {
            drops: AtomicU64::new(0),
            dropped_frames: AtomicU64::new(0),
            events: AtomicU64::new(0),
        },
    });
    (
        AudioRingProducer {
            inner: Arc::clone(&inner),
        },
        AudioRingConsumer { inner },
    )
}

pub fn default_ring(frame_rate: u32) -> (AudioRingProducer, AudioRingConsumer) {
    bounded_audio_ring(frame_rate, DEFAULT_RING_SECONDS)
}

// Wake the processor even if thread creation fails or a capture worker unwinds.
impl Drop for AudioRingProducer {
    fn drop(&mut self) {
        self.close();
    }
}

impl AudioRingProducer {
    /// Non-blocking push. Never waits for the consumer.
    pub fn try_push(&self, packet: RawAudioPacket) -> PushOutcome {
        let packet_frames = packet.frames as u64;
        let Ok(mut state) = self.inner.state.try_lock() else {
            self.inner.contention.drops.fetch_add(1, Ordering::Relaxed);
            self.inner
                .contention
                .dropped_frames
                .fetch_add(packet_frames, Ordering::Relaxed);
            self.inner.contention.events.fetch_add(1, Ordering::Relaxed);
            return PushOutcome::ContendedDrop;
        };
        if state.closed || packet_frames > self.inner.capacity_frames {
            return PushOutcome::Rejected;
        }

        let mut dropped_old_frames = 0u64;
        let mut dropped_packets = 0u64;
        let mut overflow = false;
        while state.buffered_frames + packet_frames > self.inner.capacity_frames {
            let Some(oldest) = state.queue.pop_front() else {
                break;
            };
            let frames = oldest.frames as u64;
            state.buffered_frames = state.buffered_frames.saturating_sub(frames);
            dropped_old_frames += frames;
            dropped_packets += 1;
            overflow = true;
        }
        if dropped_old_frames > 0 {
            state.dropped_frames += dropped_old_frames;
            state.dropped_packets += dropped_packets;
            state.overflow_events += 1;
        }

        state.buffered_frames += packet_frames;
        state.total_pushed_frames += packet_frames;
        state.pushed_packets += 1;
        state.peak_buffered_frames = state.peak_buffered_frames.max(state.buffered_frames);
        state.queue.push_back(packet);
        drop(state);
        self.inner.available.notify_one();
        PushOutcome::Accepted {
            dropped_old_frames,
            overflow,
        }
    }

    pub fn close(&self) {
        if let Ok(mut state) = self.inner.state.lock() {
            state.closed = true;
        }
        self.inner.available.notify_all();
    }

    #[cfg(test)]
    pub fn stats(&self) -> RingStats {
        stats_from_inner(&self.inner)
    }
}

impl AudioRingConsumer {
    pub fn pop_timeout(&self, timeout: Duration) -> PopResult {
        let mut state = self.inner.state.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(packet) = state.queue.pop_front() {
            let frames = packet.frames as u64;
            state.buffered_frames = state.buffered_frames.saturating_sub(frames);
            state.total_popped_frames += frames;
            state.popped_packets += 1;
            return PopResult::Packet(packet);
        }
        if state.closed {
            return PopResult::Closed;
        }
        let (mut state, wait) = self
            .inner
            .available
            .wait_timeout(state, timeout)
            .unwrap_or_else(|e| e.into_inner());
        if let Some(packet) = state.queue.pop_front() {
            let frames = packet.frames as u64;
            state.buffered_frames = state.buffered_frames.saturating_sub(frames);
            state.total_popped_frames += frames;
            state.popped_packets += 1;
            return PopResult::Packet(packet);
        }
        if state.closed {
            PopResult::Closed
        } else {
            let _ = wait;
            PopResult::Timeout
        }
    }

    pub fn stats(&self) -> RingStats {
        stats_from_inner(&self.inner)
    }
}

fn stats_from_inner(inner: &RingInner) -> RingStats {
    let state = inner.state.lock().unwrap_or_else(|e| e.into_inner());
    let contention_drops = inner.contention.drops.load(Ordering::Relaxed);
    let contention_frames = inner.contention.dropped_frames.load(Ordering::Relaxed);
    let contention_events = inner.contention.events.load(Ordering::Relaxed);
    let backlog_ms = if inner.frame_rate == 0 {
        0
    } else {
        state.buffered_frames.saturating_mul(1000) / inner.frame_rate as u64
    };
    RingStats {
        capacity_frames: inner.capacity_frames,
        frame_rate: inner.frame_rate,
        buffered_frames: state.buffered_frames,
        backlog_ms,
        peak_buffered_frames: state.peak_buffered_frames,
        total_pushed_frames: state.total_pushed_frames,
        total_popped_frames: state.total_popped_frames,
        pushed_packets: state.pushed_packets,
        popped_packets: state.popped_packets,
        dropped_frames: state.dropped_frames + contention_frames,
        dropped_packets: state.dropped_packets + contention_drops,
        overflow_events: state.overflow_events + contention_events,
        contention_drops,
        contention_dropped_frames: contention_frames,
        contention_events,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn packet(sequence: u64, start_frame: u64, frames: u32) -> RawAudioPacket {
        RawAudioPacket {
            sequence,
            start_frame,
            frames,
            received_at_ms: sequence * 10,
            data: vec![0u8; frames as usize * 4],
            silent: false,
            discontinuity: false,
        }
    }

    #[test]
    fn preserves_fifo_order_and_sequence_numbers() {
        let (producer, consumer) = bounded_audio_ring(48_000, 1);
        for i in 1..=5 {
            assert_eq!(
                producer.try_push(packet(i, (i - 1) * 480, 480)),
                PushOutcome::Accepted {
                    dropped_old_frames: 0,
                    overflow: false
                }
            );
        }
        let mut sequences = Vec::new();
        for _ in 0..5 {
            match consumer.pop_timeout(Duration::from_millis(10)) {
                PopResult::Packet(p) => sequences.push((p.sequence, p.start_frame, p.frames)),
                other => panic!("unexpected {other:?}"),
            }
        }
        assert_eq!(
            sequences,
            vec![
                (1, 0, 480),
                (2, 480, 480),
                (3, 960, 480),
                (4, 1440, 480),
                (5, 1920, 480)
            ]
        );
        let stats = consumer.stats();
        assert_eq!(stats.buffered_frames, 0);
        assert_eq!(stats.total_pushed_frames, 2400);
        assert_eq!(stats.total_popped_frames, 2400);
        assert_eq!(stats.dropped_frames, 0);
    }

    #[test]
    fn overflow_drops_oldest_and_reports_frames_and_events() {
        // Capacity: 1000 frames.
        let (producer, consumer) = bounded_audio_ring(1000, 1);
        producer.try_push(packet(1, 0, 400));
        producer.try_push(packet(2, 400, 400));
        let outcome = producer.try_push(packet(3, 800, 400));
        assert_eq!(
            outcome,
            PushOutcome::Accepted {
                dropped_old_frames: 400,
                overflow: true
            }
        );
        let stats = producer.stats();
        assert_eq!(stats.capacity_frames, 1000);
        assert_eq!(stats.buffered_frames, 800);
        assert_eq!(stats.dropped_frames, 400);
        assert_eq!(stats.dropped_packets, 1);
        assert_eq!(stats.overflow_events, 1);
        assert_eq!(stats.peak_buffered_frames, 800);
        assert_eq!(stats.backlog_ms, 800);

        // The oldest surviving packet is sequence 2 at frame 400: the consumer
        // can see the 400-frame gap from 0 -> 400.
        match consumer.pop_timeout(Duration::from_millis(10)) {
            PopResult::Packet(p) => assert_eq!(p.sequence, 2),
            other => panic!("unexpected {other:?}"),
        }
    }

    #[test]
    fn packet_larger_than_ring_is_rejected() {
        let (producer, _consumer) = bounded_audio_ring(1000, 1);
        assert_eq!(producer.try_push(packet(1, 0, 1001)), PushOutcome::Rejected);
        assert_eq!(producer.stats().total_pushed_frames, 0);
    }

    #[test]
    fn consumer_times_out_and_close_wakes_it() {
        let (producer, consumer) = bounded_audio_ring(48_000, 1);
        assert!(matches!(
            consumer.pop_timeout(Duration::from_millis(5)),
            PopResult::Timeout
        ));
        producer.close();
        assert!(matches!(
            consumer.pop_timeout(Duration::from_millis(5)),
            PopResult::Closed
        ));
        assert_eq!(producer.try_push(packet(1, 0, 480)), PushOutcome::Rejected);
    }

    #[test]
    fn multiple_overflows_accumulate_counters() {
        let (producer, _consumer) = bounded_audio_ring(1000, 1);
        for i in 1..=10u64 {
            producer.try_push(packet(i, (i - 1) * 400, 400));
        }
        let stats = producer.stats();
        assert_eq!(stats.buffered_frames, 800);
        assert_eq!(stats.total_pushed_frames, 4000);
        assert_eq!(stats.dropped_frames, 3200);
        assert_eq!(stats.dropped_packets, 8);
        // Each of packets 3..=10 overflowed.
        assert_eq!(stats.overflow_events, 8);
        assert!(stats.peak_buffered_frames <= 1000);
    }

    #[test]
    fn default_ring_is_thirty_seconds_at_48k() {
        let (producer, _consumer) = default_ring(48_000);
        let stats = producer.stats();
        assert_eq!(stats.capacity_frames, 48_000 * 30);
        assert_eq!(stats.backlog_ms, 0);
    }
}
