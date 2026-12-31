//! Records the synth's sound to WAV files, exactly as it sent it: 24-bit
//! stereo at 44.1 kHz. The sound's thread only hands over the packets; a
//! thread of the recorder's own writes them, as a disk can be slow.
//!
//! The file is a valid one after every second of sound, so a crash loses no
//! more than that, and what was recorded until then plays.

use std::fs::File;
use std::io::{self, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use usb_audio::format::{FRAME_BYTES, SAMPLE_BYTES, SAMPLE_RATE};

use crate::Frame;
use crate::ring::{Reader, Writer, ring};
use crate::samples::{frames_from_bytes, frames_to_bytes};

const HEADER_BYTES: usize = 44;
/// The most sound in one file: a WAV file counts its bytes in 32 bits.
const MOST_FRAMES: u64 = (u32::MAX as u64 - HEADER_BYTES as u64) / FRAME_BYTES as u64;
/// The frames that can wait for the disk: almost six seconds.
const RING_FRAMES: usize = 1 << 18;
/// The frames that are written at once.
const AT_ONCE: usize = 4096;
/// How often the thread looks for new sound.
const LOOK_EVERY: Duration = Duration::from_millis(20);
/// Files with the same name that are tried before giving up.
const MOST_NAMES: u32 = 1000;

/// The side of the sound's thread.
pub struct Tap {
    writer: Writer,
    /// Frames that did not fit, and still have to become silence.
    owed: u64,
    missed: Arc<AtomicU64>,
}

impl Tap {
    /// Records a packet of whole frames. It never waits: when the disk is too
    /// slow for seconds, what does not fit becomes silence of the same
    /// length, and is counted.
    pub fn record(&mut self, packet: &[u8]) {
        while self.owed > 0 {
            let silence = std::iter::repeat_n([0.0; 2], self.owed.min(AT_ONCE as u64) as usize);
            let written = self.writer.write(silence, Duration::ZERO) as u64;
            if written == 0 {
                break;
            }
            self.owed -= written;
        }
        let frames = packet.len() / FRAME_BYTES;
        let written = match self.owed {
            0 => self.writer.write(frames_from_bytes(packet), Duration::ZERO),
            _ => 0,
        };
        let missed = (frames - written) as u64;
        if missed > 0 {
            self.owed += missed;
            self.missed.fetch_add(missed, Ordering::Relaxed);
        }
    }
}

/// How a recording goes.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Progress {
    /// The files so far, the newest last.
    pub files: Vec<PathBuf>,
    /// The sound in them together.
    pub frames: u64,
    /// The frames among them that are silent because the disk was too slow.
    pub missed: u64,
    /// Why it ended by itself, such as a full disk. What was recorded until
    /// then is in the files.
    pub failed: Option<String>,
}

impl Progress {
    pub fn length(&self) -> Duration {
        Duration::from_secs_f64(self.frames as f64 / f64::from(SAMPLE_RATE))
    }
}

/// A recording on a thread of its own. It ends when this is dropped.
pub struct Recording {
    over: Arc<AtomicBool>,
    missed: Arc<AtomicU64>,
    progress: Arc<Mutex<Progress>>,
    thread: Option<JoinHandle<()>>,
}

impl Recording {
    /// Starts recording to `name`.wav in `folder`, which is made if it is not
    /// there. A file that exists stays as it is: the new one gets a number.
    pub fn start(folder: &Path, name: &str) -> io::Result<(Tap, Self)> {
        std::fs::create_dir_all(folder)?;
        let (folder, name) = (folder.to_path_buf(), name.to_string());
        Self::with_files(MOST_FRAMES, move || create(&folder, &name))
    }

    /// The same with files of at most `most_frames` frames, each made by
    /// `create`.
    fn with_files<F: Write + Seek + Send + 'static>(
        most_frames: u64,
        mut create: impl FnMut() -> io::Result<(PathBuf, F)> + Send + 'static,
    ) -> io::Result<(Tap, Self)> {
        let (writer, reader) = ring(RING_FRAMES);
        // Made here, so that a folder that cannot be written to is told now.
        let first = WavFile::new(create()?)?;
        let progress = Arc::new(Mutex::new(Progress {
            files: vec![first.path.clone()],
            ..Progress::default()
        }));
        let over = Arc::new(AtomicBool::new(false));
        let missed = Arc::new(AtomicU64::new(0));
        let (stop, shown) = (Arc::clone(&over), Arc::clone(&progress));
        let thread = thread::Builder::new()
            .name("recording".to_string())
            .spawn(move || {
                let result = write_all(reader, first, most_frames, &mut create, &stop, &shown);
                if let Err(error) = result {
                    lock(&shown).failed = Some(error.to_string());
                }
            })?;
        let tap = Tap {
            writer,
            owed: 0,
            missed: Arc::clone(&missed),
        };
        let recording = Self {
            over,
            missed,
            progress,
            thread: Some(thread),
        };
        Ok((tap, recording))
    }

    pub fn progress(&self) -> Progress {
        Progress {
            missed: self.missed.load(Ordering::Relaxed),
            ..lock(&self.progress).clone()
        }
    }

    /// Ends the recording with everything its [`Tap`] was given until now.
    pub fn stop(mut self) -> Progress {
        self.end();
        self.progress()
    }

    fn end(&mut self) {
        self.over.store(true, Ordering::Release);
        if let Some(thread) = self.thread.take()
            && thread.join().is_err()
        {
            lock(&self.progress).failed = Some("the recording stopped".to_string());
        }
    }
}

impl Drop for Recording {
    fn drop(&mut self) {
        self.end();
    }
}

fn lock(progress: &Mutex<Progress>) -> std::sync::MutexGuard<'_, Progress> {
    progress.lock().unwrap_or_else(PoisonError::into_inner)
}

/// A new file `name`.wav, or `name` (2).wav and so on.
fn create(folder: &Path, name: &str) -> io::Result<(PathBuf, File)> {
    for number in 1..=MOST_NAMES {
        let path = folder.join(match number {
            1 => format!("{name}.wav"),
            _ => format!("{name} ({number}).wav"),
        });
        match File::create_new(&path) {
            Ok(file) => return Ok((path, file)),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
            Err(error) => return Err(error),
        }
    }
    Err(io::ErrorKind::AlreadyExists.into())
}

/// Writes what arrives until the recording is over and nothing is left.
fn write_all<F: Write + Seek>(
    mut reader: Reader,
    mut file: WavFile<F>,
    most_frames: u64,
    create: &mut impl FnMut() -> io::Result<(PathBuf, F)>,
    over: &AtomicBool,
    progress: &Mutex<Progress>,
) -> io::Result<()> {
    let mut frames = vec![[0.0; 2]; AT_ONCE];
    loop {
        // Asked before reading, so that nothing given before it is left.
        let last = over.load(Ordering::Acquire);
        let count = reader.read(&mut frames);
        if count == 0 {
            if last {
                return file.finish();
            }
            thread::sleep(LOOK_EVERY);
            continue;
        }
        let mut rest = &frames[..count];
        while !rest.is_empty() {
            let room = most_frames - file.frames;
            if room == 0 {
                file.finish()?;
                file = WavFile::new(create()?)?;
                lock(progress).files.push(file.path.clone());
                continue;
            }
            let (now, later) = rest.split_at(rest.len().min(room as usize));
            file.write(now)?;
            lock(progress).frames += now.len() as u64;
            rest = later;
        }
    }
}

struct WavFile<F: Write + Seek> {
    path: PathBuf,
    file: F,
    /// The frames written, and those the header tells of.
    frames: u64,
    told: u64,
    bytes: Vec<u8>,
}

impl<F: Write + Seek> WavFile<F> {
    fn new((path, mut file): (PathBuf, F)) -> io::Result<Self> {
        file.write_all(&header(0))?;
        Ok(Self {
            path,
            file,
            frames: 0,
            told: 0,
            bytes: Vec::with_capacity(AT_ONCE * FRAME_BYTES),
        })
    }

    fn write(&mut self, frames: &[Frame]) -> io::Result<()> {
        self.bytes.resize(frames.len() * FRAME_BYTES, 0);
        frames_to_bytes(frames, &mut self.bytes);
        if let Err(error) = self.file.write_all(&self.bytes) {
            // The header needs no new room, so also on a full disk it can
            // tell of all that did fit.
            let _ = self.tell();
            return Err(error);
        }
        self.frames += frames.len() as u64;
        if self.frames - self.told >= u64::from(SAMPLE_RATE) {
            self.tell()?;
        }
        Ok(())
    }

    /// Has the header tell of every frame written.
    fn tell(&mut self) -> io::Result<()> {
        self.file.seek(SeekFrom::Start(0))?;
        self.file.write_all(&header(self.frames))?;
        self.file.seek(SeekFrom::End(0))?;
        self.told = self.frames;
        Ok(())
    }

    fn finish(&mut self) -> io::Result<()> {
        self.tell()?;
        self.file.flush()
    }
}

/// The header of a WAV file with `frames` frames.
fn header(frames: u64) -> [u8; HEADER_BYTES] {
    // `MOST_FRAMES` keeps this within 32 bits.
    let bytes = (frames * FRAME_BYTES as u64) as u32;
    let mut header = [0; HEADER_BYTES];
    let mut rest = &mut header[..];
    let mut put = |part: &[u8]| {
        let (now, later) = std::mem::take(&mut rest).split_at_mut(part.len());
        now.copy_from_slice(part);
        rest = later;
    };
    put(b"RIFF");
    put(&(bytes + HEADER_BYTES as u32 - 8).to_le_bytes());
    put(b"WAVEfmt ");
    put(&16u32.to_le_bytes());
    // PCM, two channels.
    put(&1u16.to_le_bytes());
    put(&2u16.to_le_bytes());
    put(&SAMPLE_RATE.to_le_bytes());
    put(&(SAMPLE_RATE * FRAME_BYTES as u32).to_le_bytes());
    put(&(FRAME_BYTES as u16).to_le_bytes());
    put(&(8 * SAMPLE_BYTES as u16).to_le_bytes());
    put(b"data");
    put(&bytes.to_le_bytes());
    header
}

#[cfg(test)]
mod tests {
    use super::*;
    use sh201_emulator::sound::{EmulatedSound, tone_frame};
    use std::io::Cursor;
    use usb_audio::Stream;

    /// A file in memory on a disk with room for `room` bytes.
    #[derive(Clone)]
    struct Disk {
        file: Arc<Mutex<Cursor<Vec<u8>>>>,
        room: usize,
    }

    impl Disk {
        fn new(room: usize) -> Self {
            let file = Arc::default();
            Self { file, room }
        }

        fn bytes(&self) -> Vec<u8> {
            self.file.lock().unwrap().get_ref().clone()
        }
    }

    impl Write for Disk {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            let mut file = self.file.lock().unwrap();
            let room = self.room.saturating_sub(file.position() as usize);
            if room == 0 {
                return Err(io::ErrorKind::StorageFull.into());
            }
            file.write(&bytes[..bytes.len().min(room)])
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    impl Seek for Disk {
        fn seek(&mut self, to: SeekFrom) -> io::Result<u64> {
            self.file.lock().unwrap().seek(to)
        }
    }

    /// The sound of a WAV file, after a check of its header. It reads what
    /// the header tells of, as a player does.
    fn sound(file: &[u8]) -> &[u8] {
        let number = |at: usize| u32::from_le_bytes(file[at..at + 4].try_into().unwrap()) as usize;
        assert_eq!(&file[..4], b"RIFF");
        assert_eq!(&file[8..16], b"WAVEfmt ");
        assert_eq!((number(16), number(24), number(28)), (16, 44_100, 264_600));
        assert_eq!(file[20..24], [1, 0, 2, 0]);
        assert_eq!(file[32..36], [6, 0, 24, 0]);
        assert_eq!(&file[36..40], b"data");
        assert_eq!(number(4), number(40) + 36);
        &file[HEADER_BYTES..HEADER_BYTES + number(40)]
    }

    fn tone(frames: std::ops::Range<u64>) -> Vec<u8> {
        frames.flat_map(tone_frame).collect()
    }

    fn wait_for(recording: &Recording, frames: u64) {
        while recording.progress().frames < frames {
            thread::sleep(Duration::from_millis(1));
        }
    }

    /// A folder of its own, that is removed afterwards.
    struct Folder(PathBuf);

    impl Folder {
        fn new(name: &str) -> Self {
            let name = format!("sh201-recorder-{name}-{}", std::process::id());
            Self(std::env::temp_dir().join(name))
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn a_recording_equals_what_the_synth_sent() {
        let folder = Folder::new("equals");
        let (mut tap, recording) = Recording::start(&folder.0, "take").unwrap();
        let mut stream = Stream::new(EmulatedSound::simulated(0), 4);
        for _ in 0..3000 {
            let step = stream.step(&mut |from: &[u8], _: &mut [u8]| tap.record(from));
            step.unwrap();
        }
        let progress = recording.stop();
        assert_eq!(progress.frames, 132_300);
        assert_eq!(progress.length(), Duration::from_secs(3));
        assert_eq!((progress.missed, progress.failed), (0, None));
        assert_eq!(progress.files, [folder.0.join("take.wav")]);
        let file = std::fs::read(&progress.files[0]).unwrap();
        assert!(sound(&file) == tone(0..132_300));
        assert_eq!(file.len(), HEADER_BYTES + 132_300 * FRAME_BYTES);
    }

    #[test]
    fn it_never_overwrites_a_file() {
        let folder = Folder::new("keeps");
        std::fs::create_dir_all(&folder.0).unwrap();
        std::fs::write(folder.0.join("take.wav"), "mine").unwrap();
        for number in 2..=3 {
            let (_, recording) = Recording::start(&folder.0, "take").unwrap();
            let expected = folder.0.join(format!("take ({number}).wav"));
            assert_eq!(recording.stop().files, [expected]);
        }
        assert_eq!(std::fs::read(folder.0.join("take.wav")).unwrap(), b"mine");
    }

    #[test]
    fn after_a_crash_at_most_a_second_is_lost() {
        let disk = Disk::new(usize::MAX);
        let on_disk = disk.clone();
        let (mut tap, recording) =
            Recording::with_files(MOST_FRAMES, move || Ok((PathBuf::new(), disk.clone()))).unwrap();
        tap.record(&tone(0..100_000));
        wait_for(&recording, 100_000);
        // As the file is now, without its end.
        let file = on_disk.bytes();
        let kept = sound(&file);
        assert!(kept.len() / FRAME_BYTES > 100_000 - 44_100);
        assert!(*kept == tone(0..100_000)[..kept.len()]);
    }

    #[test]
    fn a_full_disk_leaves_a_file_that_plays() {
        let room = 1_000_000;
        let disk = Disk::new(room);
        let on_disk = disk.clone();
        let (mut tap, recording) =
            Recording::with_files(MOST_FRAMES, move || Ok((PathBuf::new(), disk.clone()))).unwrap();
        tap.record(&tone(0..200_000));
        let progress = recording.stop();
        assert!(progress.failed.is_some());
        let file = on_disk.bytes();
        let kept = sound(&file);
        assert_eq!(kept.len() as u64, progress.frames * FRAME_BYTES as u64);
        assert!(kept.len() > room - 2 * AT_ONCE * FRAME_BYTES);
        assert!(*kept == tone(0..200_000)[..kept.len()]);
        // Nobody writes any more, but the sound's thread does not mind.
        tap.record(&tone(0..44));
    }

    #[test]
    fn a_full_file_goes_on_in_the_next_without_a_gap() {
        let disks = [(); 3].map(|()| Disk::new(usize::MAX));
        let mut next = disks.clone().into_iter().enumerate();
        let create = move || {
            let (number, disk) = next.next().ok_or(io::ErrorKind::Other)?;
            Ok((PathBuf::from(number.to_string()), disk))
        };
        let (mut tap, recording) = Recording::with_files(10_000, create).unwrap();
        tap.record(&tone(0..25_000));
        let progress = recording.stop();
        assert_eq!(progress.files, ["0", "1", "2"].map(PathBuf::from));
        assert_eq!(progress.frames, 25_000);
        let files = disks.map(|disk| disk.bytes());
        let lengths = files.each_ref().map(|file| sound(file).len() / FRAME_BYTES);
        assert_eq!(lengths, [10_000, 10_000, 5_000]);
        assert!(files.each_ref().map(|file| sound(file)).concat() == tone(0..25_000));
    }

    #[test]
    fn the_largest_file_still_has_a_right_header() {
        let header = header(MOST_FRAMES);
        let number = |at: usize| u32::from_le_bytes(header[at..at + 4].try_into().unwrap());
        assert_eq!(u64::from(number(40)), MOST_FRAMES * 6);
        assert_eq!(number(4), number(40) + 36);
        // Hours of sound: more than four.
        assert_eq!(MOST_FRAMES / 44_100 / 3600, 4);
    }

    #[test]
    fn what_the_disk_is_too_slow_for_becomes_silence_of_the_same_length() {
        // Without a thread that reads, the ring fills up.
        let (writer, mut reader) = ring(1000);
        let missed = Arc::new(AtomicU64::new(0));
        let mut tap = Tap {
            writer,
            owed: 0,
            missed: Arc::clone(&missed),
        };
        tap.record(&tone(0..1000));
        tap.record(&tone(1000..1100));
        assert_eq!(missed.load(Ordering::Relaxed), 76);
        let mut frames = [[9.0; 2]; 1024];
        assert_eq!(reader.read(&mut frames), 1024);
        tap.record(&tone(1100..1200));
        let mut frames = [[9.0; 2]; 1024];
        assert_eq!(reader.read(&mut frames), 176);
        assert!(frames[..76].iter().all(|frame| *frame == [0.0; 2]));
        let mut bytes = [0; 600];
        frames_to_bytes(&frames[76..176], &mut bytes);
        assert!(bytes[..] == tone(1100..1200));
    }

    #[test]
    fn a_folder_that_cannot_be_made_is_told_at_once() {
        let folder = Folder::new("refused");
        std::fs::write(&folder.0, "a file").unwrap();
        assert!(Recording::start(&folder.0, "take").is_err());
        std::fs::remove_file(&folder.0).unwrap();
    }
}
