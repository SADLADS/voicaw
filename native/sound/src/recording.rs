//! What a microphone hears, as a file: Opus in WebM, which is what Chrome makes of a recording, so every browser that
//! plays those plays ours.

use crate::opus::{Encoder, PACKET};
use crate::{FRAME, Frame, RATE};

/// Opus at this rate is clear speech: 20 minutes are about 7 MB.
const BITS: i32 = 48_000;
/// Packets in a cluster, which is as near as a player gets when it goes somewhere: a second.
const TOGETHER: usize = 50;
const PACKET_MS: usize = PACKET * 1000 / RATE as usize;

/// A recording that's going on. All of it is in memory.
pub struct Recording {
    encoder: Encoder,
    late_by: usize,
    /// What isn't a whole packet yet.
    waiting: Vec<f32>,
    packets: Vec<Vec<u8>>,
    frames: usize,
}

impl Recording {
    pub fn new() -> Option<Self> {
        let mut encoder = Encoder::new(BITS)?;
        let late_by = encoder.late_by();
        let waiting = Vec::with_capacity(PACKET);
        Some(Self { encoder, late_by, waiting, packets: Vec::new(), frames: 0 })
    }

    pub fn hear(&mut self, frame: &Frame) {
        self.frames += 1;
        self.add(frame);
    }

    fn add(&mut self, sound: &[f32]) {
        for sample in sound {
            self.waiting.push(*sample);
            if let Ok(packet) = <&[f32; PACKET]>::try_from(self.waiting.as_slice()) {
                // One that fails is left out: a gap of 20 ms.
                self.packets.extend(self.encoder.encode(packet));
                self.waiting.clear();
            }
        }
    }

    pub fn seconds(&self) -> f64 {
        (self.frames * FRAME) as f64 / f64::from(RATE)
    }

    /// The file, of the type `audio/webm;codecs=opus`.
    pub fn file(mut self) -> Vec<u8> {
        // The end of what was said comes out only once something follows it.
        let whole = (self.waiting.len() + self.late_by).next_multiple_of(PACKET);
        self.add(&vec![0.; whole - self.waiting.len()]);
        webm(&self.packets, self.late_by)
    }
}

/// `id` with `inside`, as everything in the file is written.
fn element(id: u32, inside: &[u8]) -> Vec<u8> {
    let id = id.to_be_bytes();
    let mut all: Vec<u8> = id.into_iter().skip_while(|byte| *byte == 0).collect();
    // Its length in 8 bytes, which is always allowed.
    all.extend((0x0100_0000_0000_0000 | inside.len() as u64).to_be_bytes());
    all.extend(inside);
    all
}

fn number(id: u32, value: usize) -> Vec<u8> {
    element(id, &(value as u64).to_be_bytes())
}

/// `late_by`: samples at its start that aren't to be heard.
fn webm(packets: &[Vec<u8>], late_by: usize) -> Vec<u8> {
    let nanoseconds = |samples: usize| samples * 1_000_000_000 / RATE as usize;
    let head = [
        number(0x4286, 1),
        number(0x42F7, 1),
        number(0x42F2, 4),
        number(0x42F3, 8),
        element(0x4282, b"webm"),
        number(0x4287, 4),
        number(0x4285, 2),
    ];
    let about = [
        // Times are in milliseconds.
        number(0x2A_D7B1, 1_000_000),
        element(0x4489, &((packets.len() * PACKET_MS) as f64).to_be_bytes()),
        element(0x4D80, b"voicaw"),
        element(0x5741, b"voicaw"),
    ];
    // How Opus says what it is: version, channels, samples to leave out, rate, no change of volume, one stream.
    let mut opus = b"OpusHead\x01\x01".to_vec();
    opus.extend((late_by as u16).to_le_bytes());
    opus.extend(RATE.to_le_bytes());
    opus.extend([0, 0, 0]);
    let sound = [element(0xB5, &f64::from(RATE).to_be_bytes()), number(0x9F, 1)];
    let track = [
        number(0xD7, 1),
        number(0x73C5, 1),
        // Sound.
        number(0x83, 2),
        element(0x86, b"A_OPUS"),
        element(0x63A2, &opus),
        number(0x56AA, nanoseconds(late_by)),
        // What a player has to hear before the place it goes to: 80 ms.
        number(0x56BB, 80_000_000),
        element(0xE1, &sound.concat()),
    ];
    let mut inside = [
        element(0x1549_A966, &about.concat()),
        element(0x1654_AE6B, &element(0xAE, &track.concat())),
    ]
    .concat();
    let mut places = Vec::new();
    for (index, together) in packets.chunks(TOGETHER).enumerate() {
        let time = index * TOGETHER * PACKET_MS;
        let place = [number(0xF7, 1), number(0xF1, inside.len())].concat();
        places.extend(element(0xBB, &[number(0xB3, time), element(0xB7, &place)].concat()));
        let mut cluster = number(0xE7, time);
        for (after, packet) in together.iter().enumerate() {
            // Of the first track, this long after the cluster's time, and it needs none before it.
            let mut block = vec![0x81];
            block.extend(((after * PACKET_MS) as u16).to_be_bytes());
            block.push(0x80);
            block.extend(packet);
            cluster.extend(element(0xA3, &block));
        }
        inside.extend(element(0x1F43_B675, &cluster));
    }
    if !places.is_empty() {
        inside.extend(element(0x1C53_BB6B, &places));
    }
    [element(0x1A45_DFA3, &head.concat()), element(0x1853_8067, &inside)].concat()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What's in it: ids, and what each has.
    fn read(mut file: &[u8]) -> Vec<(u32, &[u8])> {
        let mut all = Vec::new();
        while let Some(first) = file.first() {
            let long = first.leading_zeros() as usize + 1;
            let id = file[..long].iter().fold(0, |id, byte| id << 8 | u32::from(*byte));
            let length: [u8; 8] = file[long..long + 8].try_into().unwrap();
            assert_eq!(length[0], 1);
            let length = (u64::from_be_bytes(length) & 0x00FF_FFFF_FFFF_FFFF) as usize;
            let from = long + 8;
            all.push((id, &file[from..from + length]));
            file = &file[from + length..];
        }
        all
    }

    #[test]
    fn a_recording_is_a_whole_file() {
        let mut recording = Recording::new().unwrap();
        for frame in 0..250 {
            let sample = |n| ((frame * FRAME + n) as f32 * 0.03).sin() * 0.3;
            recording.hear(&std::array::from_fn(sample));
        }
        assert_eq!((recording.seconds(), recording.late_by), (2.5, 312));
        let file = recording.file();
        let all = read(&file);
        assert_eq!((all.len(), all[0].0, all[1].0), (2, 0x1A45_DFA3, 0x1853_8067));
        let segment = all[1].1;
        let parts = read(segment);
        let clusters: Vec<_> = parts.iter().filter(|(id, _)| *id == 0x1F43_B675).collect();
        // Three seconds begun, 125 packets and one for what came late.
        assert_eq!(clusters.len(), 3);
        let blocks = clusters.iter().flat_map(|(_, inside)| read(inside));
        let blocks: Vec<_> = blocks.filter(|(id, _)| *id == 0xA3).collect();
        assert_eq!(blocks.len(), 126);
        // About as many bits as it's to have.
        let bytes: usize = blocks.iter().map(|(_, block)| block.len()).sum();
        assert!((3000..25_000).contains(&bytes), "{bytes}");
        // Every place it says is where a cluster is.
        let (_, places) = parts.last().unwrap();
        for (_, point) in read(places) {
            let place = read(read(point)[1].1)[1].1;
            let place = u64::from_be_bytes(place.try_into().unwrap()) as usize;
            assert!(segment[place..].starts_with(&[0x1F, 0x43, 0xB6, 0x75]));
        }
        // Nothing said is a file too.
        assert_eq!(read(&Recording::new().unwrap().file()).len(), 2);
    }
}
