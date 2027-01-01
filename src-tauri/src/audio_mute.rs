//! Temporarily mutes the default Windows audio output device during dictation
//! using WASAPI (`IAudioEndpointVolume`), restoring the previous mute state on drop.
//! If the user had already muted their output before recording started, it is left muted.

pub struct MuteGuard {
    #[cfg(windows)]
    was_muted_by_us: bool,
}

impl MuteGuard {
    /// Mutes the default render endpoint if it is currently unmuted.
    /// Returns a guard that restores unmute on `restore()` or `Drop`.
    pub fn acquire() -> Self {
        #[cfg(windows)]
        {
            let was_muted_by_us = win_mute::set_default_output_mute_if_unmuted();
            Self { was_muted_by_us }
        }
        #[cfg(not(windows))]
        {
            Self {}
        }
    }

    /// Explicitly restores the previous mute state (also called automatically on Drop).
    pub fn restore(mut self) {
        self.restore_inner();
    }

    fn restore_inner(&mut self) {
        #[cfg(windows)]
        {
            if self.was_muted_by_us {
                self.was_muted_by_us = false;
                win_mute::unmute_default_output();
            }
        }
    }
}

impl Drop for MuteGuard {
    fn drop(&mut self) {
        self.restore_inner();
    }
}

#[cfg(windows)]
mod win_mute {
    use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
    use windows::Win32::Media::Audio::{
        eConsole, eRender, IMMDeviceEnumerator, MMDeviceEnumerator,
    };
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_ALL, COINIT_MULTITHREADED,
    };

    fn with_endpoint_volume<T, F>(f: F) -> Option<T>
    where
        F: FnOnce(&IAudioEndpointVolume) -> windows::core::Result<T>,
    {
        unsafe {
            let hr = CoInitializeEx(None, COINIT_MULTITHREADED);
            let should_uninit = hr.is_ok();

            let result = (|| -> windows::core::Result<T> {
                let enumerator: IMMDeviceEnumerator =
                    CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
                let device = enumerator.GetDefaultAudioEndpoint(eRender, eConsole)?;
                let endpoint: IAudioEndpointVolume = device.Activate(CLSCTX_ALL, None)?;
                f(&endpoint)
            })();

            if should_uninit {
                CoUninitialize();
            }

            result.ok()
        }
    }

    pub fn set_default_output_mute_if_unmuted() -> bool {
        with_endpoint_volume(|endpoint| unsafe {
            let already_muted = endpoint.GetMute()?.as_bool();
            if already_muted {
                return Ok(false);
            }
            endpoint.SetMute(true, std::ptr::null())?;
            Ok(true)
        })
        .unwrap_or(false)
    }

    pub fn unmute_default_output() {
        let _ = with_endpoint_volume(|endpoint| unsafe {
            endpoint.SetMute(false, std::ptr::null())?;
            Ok(())
        });
    }
}
