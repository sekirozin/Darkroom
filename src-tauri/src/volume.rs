//! Volume da saída de som padrão.

use serde::Serialize;
use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
use windows::Win32::Media::Audio::{eMultimedia, eRender, IMMDeviceEnumerator, MMDeviceEnumerator};
use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_ALL};

#[derive(Serialize)]
pub struct Volume {
    level: f32,
    muted: bool,
}

/// Muda o que vier preenchido e devolve como ficou.
pub fn change(level: Option<f32>, muted: Option<bool>) -> windows::core::Result<Volume> {
    unsafe {
        let devices: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let output: IAudioEndpointVolume =
            devices.GetDefaultAudioEndpoint(eRender, eMultimedia)?.Activate(CLSCTX_ALL, None)?;
        if let Some(level) = level {
            output.SetMasterVolumeLevelScalar(level.clamp(0.0, 1.0), std::ptr::null())?;
        }
        if let Some(muted) = muted {
            output.SetMute(muted, std::ptr::null())?;
        }
        Ok(Volume { level: output.GetMasterVolumeLevelScalar()?, muted: output.GetMute()?.as_bool() })
    }
}
