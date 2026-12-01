#![allow(non_snake_case)]

use std::sync::mpsc::Sender;

use windows::core::{implement, Result, PCWSTR};
use windows::Win32::Foundation::PROPERTYKEY;
use windows::Win32::Media::Audio::Endpoints::{
    IAudioEndpointVolume, IAudioEndpointVolumeCallback, IAudioEndpointVolumeCallback_Impl,
};
use windows::Win32::Media::Audio::{
    EDataFlow, ERole, IMMDeviceEnumerator, IMMNotificationClient, IMMNotificationClient_Impl,
    AUDIO_VOLUME_NOTIFICATION_DATA, DEVICE_STATE,
};

use crate::audio;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AudioEvent {
    Devices,
    Volume,
}

#[implement(IMMNotificationClient)]
struct DeviceListener(Sender<AudioEvent>);

impl DeviceListener {
    fn notify(&self) -> Result<()> {
        let _ = self.0.send(AudioEvent::Devices);
        Ok(())
    }
}

impl IMMNotificationClient_Impl for DeviceListener_Impl {
    fn OnDeviceStateChanged(&self, _id: &PCWSTR, _state: DEVICE_STATE) -> Result<()> {
        self.notify()
    }

    fn OnDeviceAdded(&self, _id: &PCWSTR) -> Result<()> {
        self.notify()
    }

    fn OnDeviceRemoved(&self, _id: &PCWSTR) -> Result<()> {
        self.notify()
    }

    fn OnDefaultDeviceChanged(&self, _flow: EDataFlow, _role: ERole, _id: &PCWSTR) -> Result<()> {
        self.notify()
    }

    fn OnPropertyValueChanged(&self, _id: &PCWSTR, _key: &PROPERTYKEY) -> Result<()> {
        Ok(())
    }
}

#[implement(IAudioEndpointVolumeCallback)]
struct VolumeListener(Sender<AudioEvent>);

impl IAudioEndpointVolumeCallback_Impl for VolumeListener_Impl {
    fn OnNotify(&self, _data: *mut AUDIO_VOLUME_NOTIFICATION_DATA) -> Result<()> {
        let _ = self.0.send(AudioEvent::Volume);
        Ok(())
    }
}

pub struct AudioEvents {
    enumerator: IMMDeviceEnumerator,
    device_listener: IMMNotificationClient,
    volume_listener: IAudioEndpointVolumeCallback,
    watched_endpoints: Vec<IAudioEndpointVolume>,
}

impl AudioEvents {
    pub fn subscribe(sender: Sender<AudioEvent>) -> Result<Self> {
        let enumerator = audio::enumerator()?;
        let device_listener: IMMNotificationClient = DeviceListener(sender.clone()).into();
        unsafe { enumerator.RegisterEndpointNotificationCallback(&device_listener)? };
        Ok(Self {
            enumerator,
            device_listener,
            volume_listener: VolumeListener(sender).into(),
            watched_endpoints: Vec::new(),
        })
    }

    pub fn watch_volumes<'a>(&mut self, ids: impl IntoIterator<Item = &'a str>) {
        self.unwatch_volumes();
        for id in ids {
            let Ok(endpoint) = audio::endpoint_volume(id) else { continue };
            if unsafe { endpoint.RegisterControlChangeNotify(&self.volume_listener) }.is_ok() {
                self.watched_endpoints.push(endpoint);
            }
        }
    }

    fn unwatch_volumes(&mut self) {
        for endpoint in self.watched_endpoints.drain(..) {
            let _ = unsafe { endpoint.UnregisterControlChangeNotify(&self.volume_listener) };
        }
    }
}

impl Drop for AudioEvents {
    fn drop(&mut self) {
        self.unwatch_volumes();
        let _ = unsafe { self.enumerator.UnregisterEndpointNotificationCallback(&self.device_listener) };
    }
}
