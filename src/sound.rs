//! Small per-player PCM queue. Every WAVEHDR and its samples stay pinned
//! until the device has returned them. Volume only changes this application's PCM.
use std::{collections::VecDeque, mem::size_of, ptr::null_mut};
use windows_sys::Win32::Media::Audio::*;
struct Block {
    header: Box<WAVEHDR>,
    _pcm: Vec<u8>,
}
pub struct Output {
    device: HWAVEOUT,
    pending: VecDeque<Block>,
}
const SIZE: u32 = size_of::<WAVEHDR>() as u32;
impl Output {
    pub fn new(ch: u32, rate: u32, bits: u32) -> Option<Self> {
        if !(1..=2).contains(&ch) || bits != 16 || !(8000..=192000).contains(&rate) {
            return None;
        }
        let fmt = WAVEFORMATEX {
            wFormatTag: WAVE_FORMAT_PCM as u16,
            nChannels: ch as u16,
            nSamplesPerSec: rate,
            nAvgBytesPerSec: rate * ch * 2,
            nBlockAlign: (ch * 2) as u16,
            wBitsPerSample: 16,
            cbSize: 0,
        };
        let mut device = null_mut();
        if unsafe { waveOutOpen(&mut device, WAVE_MAPPER, &fmt, 0, 0, 0) } != 0 {
            return None;
        }
        Some(Self {
            device,
            pending: VecDeque::new(),
        })
    }
    fn reap(&mut self) {
        while let Some(b) = self.pending.front_mut() {
            if unsafe { waveOutUnprepareHeader(self.device, &mut *b.header, SIZE) } != 0 {
                break;
            }
            self.pending.pop_front();
        }
    }
    pub fn push(&mut self, mut pcm: Vec<u8>, volume: u8) {
        self.reap();
        if self.pending.len() >= 32 || pcm.is_empty() {
            return;
        }
        if volume < 100 {
            for p in pcm.as_chunks_mut::<2>().0 {
                let v = i16::from_le_bytes(*p) as i32 * volume as i32 / 100;
                *p = (v as i16).to_le_bytes();
            }
        }
        let mut h = Box::new(WAVEHDR {
            lpData: pcm.as_mut_ptr(),
            dwBufferLength: pcm.len() as u32,
            ..Default::default()
        });
        unsafe {
            if waveOutPrepareHeader(self.device, &mut *h, SIZE) != 0 {
                return;
            }
            if waveOutWrite(self.device, &mut *h, SIZE) != 0 {
                waveOutUnprepareHeader(self.device, &mut *h, SIZE);
                return;
            }
        }
        self.pending.push_back(Block {
            header: h,
            _pcm: pcm,
        });
    }
    pub fn pause(&self, paused: bool) {
        unsafe {
            if paused {
                waveOutPause(self.device);
            } else {
                waveOutRestart(self.device);
            }
        }
    }
    pub fn reset(&mut self) {
        unsafe {
            waveOutReset(self.device);
        }
        self.reap();
    }
}
impl Drop for Output {
    fn drop(&mut self) {
        self.reset();
        unsafe {
            waveOutClose(self.device);
        }
        // A malfunctioning device must never be given dangling sample pointers.
        for b in self.pending.drain(..) {
            std::mem::forget(b)
        }
    }
}
