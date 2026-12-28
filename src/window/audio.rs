//! Savoir si AERO se fait entendre : Windows le sait pour chaque programme, comme dans son
//! mélangeur. Chromium, lui, annonce le début d'un son mais jamais sa fin.

use windows::Win32::Media::Audio::{
    AudioSessionStateActive, DEVICE_STATE_ACTIVE, IAudioSessionControl2, IAudioSessionManager2,
    IMMDeviceEnumerator, MMDeviceEnumerator, eRender,
};
use windows::Win32::System::Com::{CLSCTX_ALL, CoCreateInstance};
use windows::core::{Interface, Result};
use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
use windows_sys::Win32::System::Threading::{
    GetCurrentProcess, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
};

/// Vrai si un processus d'AERO joue un son, et dans le doute.
pub fn sounding() -> bool {
    playing().unwrap_or(true)
}

fn playing() -> Result<bool> {
    let own = program(None);
    // SAFETY: COM est ouvert sur le fil de l'interface ; chaque objet se libère de lui-même.
    unsafe {
        let devices: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let outputs = devices.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE)?;
        for output in 0..outputs.GetCount()? {
            let manager: IAudioSessionManager2 =
                outputs.Item(output)?.Activate(CLSCTX_ALL, None)?;
            let sessions = manager.GetSessionEnumerator()?;
            for at in 0..sessions.GetCount()? {
                let session = sessions.GetSession(at)?;
                // Le son de toutes les pages sort d'un seul processus de Chromium.
                if session.GetState()? == AudioSessionStateActive
                    && program(Some(
                        session.cast::<IAudioSessionControl2>()?.GetProcessId()?,
                    )) == own
                {
                    return Ok(true);
                }
            }
        }
    }
    Ok(false)
}

/// Chemin du programme de ce processus, ou d'AERO.
fn program(id: Option<u32>) -> Option<Vec<u16>> {
    let mut path = [0; 1024];
    let mut len = path.len() as u32;
    // SAFETY: `path` a la taille annoncée ; la poignée ouverte ici est refermée ici.
    let known = unsafe {
        let process: HANDLE = match id {
            Some(id) => OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, id),
            None => GetCurrentProcess(),
        };
        let known = QueryFullProcessImageNameW(process, 0, path.as_mut_ptr(), &mut len);
        if id.is_some() && !process.is_null() {
            CloseHandle(process);
        }
        known != 0
    };
    known.then(|| path[..len as usize].to_vec())
}
