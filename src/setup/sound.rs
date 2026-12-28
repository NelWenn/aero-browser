//! Le son d'ouverture, joué une seule fois, et l'horloge qu'il donne à l'image.
//!
//! Sons bruts et `waveOut` : le décodeur de Windows manque aux éditions N.

use std::ptr;

use windows_sys::Win32::Media::Audio::*;
use windows_sys::Win32::Media::{MMTIME, TIME_BYTES, TIME_SAMPLES};

/// Epidemic Sound, sous licence du propriétaire : 44,1 kHz, 16 bits, stéréo, niveau déjà réglé.
static INTRO: &[u8] = include_bytes!("../../assets/intro.pcm");
const RATE: u32 = 44_100;
const FRAME: u32 = 4;

pub struct Sound {
    device: HWAVEOUT,
    header: Box<WAVEHDR>,
}

impl Sound {
    /// Rien si le PC n'a pas de sortie audio.
    pub fn play() -> Option<Self> {
        let format = WAVEFORMATEX {
            wFormatTag: WAVE_FORMAT_PCM as u16,
            nChannels: 2,
            nSamplesPerSec: RATE,
            nAvgBytesPerSec: RATE * FRAME,
            nBlockAlign: FRAME as u16,
            wBitsPerSample: 16,
            cbSize: 0,
        };
        let header = Box::new(WAVEHDR {
            lpData: INTRO.as_ptr().cast_mut(),
            dwBufferLength: INTRO.len() as u32,
            // SAFETY: structure de nombres et de pointeurs, valide à zéro.
            ..unsafe { std::mem::zeroed() }
        });
        let mut sound = Self {
            device: ptr::null_mut(),
            header,
        };
        // SAFETY: le format et l'en-tête vivent pendant les appels ; l'en-tête ne bouge pas (Box) et
        // `Drop` le retire. Windows ne fait que lire les sons.
        unsafe {
            if waveOutOpen(&mut sound.device, WAVE_MAPPER, &format, 0, 0, CALLBACK_NULL) != 0 {
                sound.device = ptr::null_mut();
                return None;
            }
            let size = size_of::<WAVEHDR>() as u32;
            let ready = waveOutPrepareHeader(sound.device, &mut *sound.header, size) == 0
                && waveOutWrite(sound.device, &mut *sound.header, size) == 0;
            ready.then_some(sound)
        }
    }

    /// Secondes déjà sorties des haut-parleurs.
    pub fn heard(&self) -> Option<f32> {
        // SAFETY: appareil ouvert, structure de sortie de la bonne taille.
        unsafe {
            let mut at: MMTIME = std::mem::zeroed();
            at.wType = TIME_BYTES;
            if waveOutGetPosition(self.device, &mut at, size_of::<MMTIME>() as u32) != 0 {
                return None;
            }
            match at.wType {
                TIME_BYTES => Some(at.u.cb as f32 / (RATE * FRAME) as f32),
                TIME_SAMPLES => Some(at.u.sample as f32 / RATE as f32),
                _ => None,
            }
        }
    }
}

impl Drop for Sound {
    fn drop(&mut self) {
        if self.device.is_null() {
            return;
        }
        // SAFETY: appareil ouvert par `play` ; l'arrêt rend l'en-tête avant qu'il soit retiré.
        unsafe {
            waveOutReset(self.device);
            waveOutUnprepareHeader(self.device, &mut *self.header, size_of::<WAVEHDR>() as u32);
            waveOutClose(self.device);
        }
    }
}
