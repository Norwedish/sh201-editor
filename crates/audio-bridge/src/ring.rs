//! Frames from one thread to another. Neither side ever waits for the other,
//! as both are the threads of a sound stream.

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::time::Duration;

use crate::Frame;

struct Ring {
    /// Each frame's two samples as their bits. The length is a power of two.
    frames: Box<[AtomicU64]>,
    /// The frames written and read so far. They may wrap around.
    written: AtomicUsize,
    read: AtomicUsize,
    /// When the last frames were written, in nanoseconds.
    written_at: AtomicU64,
    /// How many frames that were.
    last_write: AtomicUsize,
}

impl Ring {
    fn slot(&self, index: usize) -> &AtomicU64 {
        &self.frames[index & (self.frames.len() - 1)]
    }

    fn len(&self) -> usize {
        // Acquire: the frames up to here can be read, and their time.
        let written = self.written.load(Ordering::Acquire);
        written.wrapping_sub(self.read.load(Ordering::Acquire))
    }
}

/// The side that brings frames.
pub struct Writer(Arc<Ring>);

/// The side that takes them.
pub struct Reader(Arc<Ring>);

/// A ring with room for at least `frames` frames.
pub fn ring(frames: usize) -> (Writer, Reader) {
    let size = frames.max(2).next_power_of_two();
    let ring = Arc::new(Ring {
        frames: (0..size).map(|_| AtomicU64::new(0)).collect(),
        written: AtomicUsize::new(0),
        read: AtomicUsize::new(0),
        written_at: AtomicU64::new(0),
        last_write: AtomicUsize::new(0),
    });
    (Writer(Arc::clone(&ring)), Reader(ring))
}

impl Writer {
    /// Adds the frames that arrived at `now`, and gives how many. Frames for
    /// which there is no room are left out: then nobody has read for long.
    pub fn write(&mut self, frames: impl IntoIterator<Item = Frame>, now: Duration) -> usize {
        let ring = &self.0;
        let start = ring.written.load(Ordering::Relaxed);
        let room = ring.frames.len() - ring.len();
        let mut count = 0;
        for [left, right] in frames.into_iter().take(room) {
            let bits = (u64::from(left.to_bits()) << 32) | u64::from(right.to_bits());
            ring.slot(start.wrapping_add(count))
                .store(bits, Ordering::Relaxed);
            count += 1;
        }
        let nanoseconds = u64::try_from(now.as_nanos()).unwrap_or(u64::MAX);
        ring.written_at.store(nanoseconds, Ordering::Relaxed);
        ring.last_write.store(count, Ordering::Relaxed);
        // Release: whoever sees this count, sees the frames and their time.
        ring.written
            .store(start.wrapping_add(count), Ordering::Release);
        count
    }
}

impl Reader {
    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// When frames last arrived, and how many.
    pub fn last_write(&self) -> (Duration, usize) {
        let nanoseconds = self.0.written_at.load(Ordering::Relaxed);
        (
            Duration::from_nanos(nanoseconds),
            self.0.last_write.load(Ordering::Relaxed),
        )
    }

    /// Fills `frames` with the oldest frames, as far as there are any, and
    /// gives how many.
    pub fn read(&mut self, frames: &mut [Frame]) -> usize {
        let count = frames.len().min(self.len());
        let start = self.0.read.load(Ordering::Relaxed);
        for (index, frame) in frames[..count].iter_mut().enumerate() {
            let slot = self.0.slot(start.wrapping_add(index));
            let bits = slot.load(Ordering::Relaxed);
            *frame = [
                f32::from_bits((bits >> 32) as u32),
                f32::from_bits(bits as u32),
            ];
        }
        self.skip(count);
        count
    }

    /// Leaves out the oldest frames, and gives how many there were.
    pub fn skip(&mut self, frames: usize) -> usize {
        let count = frames.min(self.len());
        let start = self.0.read.load(Ordering::Relaxed);
        // Release: the writer may use these slots again only after this.
        self.0
            .read
            .store(start.wrapping_add(count), Ordering::Release);
        count
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::thread;

    const NOW: Duration = Duration::from_millis(5);

    #[test]
    fn frames_come_out_in_order_and_unchanged() {
        let (mut writer, mut reader) = ring(8);
        let frames = [[0.5, -0.25], [f32::MIN_POSITIVE, 1.0], [-1.0, 0.0]];
        for _ in 0..10 {
            assert_eq!(writer.write(frames, NOW), 3);
            assert_eq!(reader.last_write(), (NOW, 3));
            let mut out = [[9.0; 2]; 4];
            assert_eq!(reader.read(&mut out), 3);
            assert_eq!(out, [frames[0], frames[1], frames[2], [9.0; 2]]);
        }
        assert!(reader.is_empty());
    }

    #[test]
    fn a_full_ring_leaves_out_the_newest() {
        let (mut writer, mut reader) = ring(4);
        assert_eq!(writer.write((0..6).map(|n| [n as f32; 2]), NOW), 4);
        assert_eq!(reader.skip(3), 3);
        let mut out = [[9.0; 2]; 4];
        assert_eq!(reader.read(&mut out), 1);
        assert_eq!(out[0], [3.0; 2]);
    }

    #[test]
    fn two_threads_lose_nothing() {
        const FRAMES: usize = 200_000;
        let (mut writer, mut reader) = ring(64);
        let writing = thread::spawn(move || {
            let mut next = 0;
            while next < FRAMES {
                let end = (next + 7).min(FRAMES);
                next += writer.write((next..end).map(|n| [n as f32, -(n as f32)]), NOW);
                thread::yield_now();
            }
        });
        let mut expected = 0;
        let mut out = [[0.0; 2]; 11];
        while expected < FRAMES {
            let count = reader.read(&mut out);
            for frame in &out[..count] {
                assert_eq!(*frame, [expected as f32, -(expected as f32)]);
                expected += 1;
            }
            thread::yield_now();
        }
        writing.join().unwrap();
    }
}
