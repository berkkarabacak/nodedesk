//! The graphics card that shows a screen and does all the work on its pictures.

use super::displays::Monitor;
use windows::core::{Interface, Result};
use windows::Win32::Foundation::{E_FAIL, HMODULE, LUID};
use windows::Win32::Graphics::Direct3D::*;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::*;

#[derive(Clone)]
pub struct Card {
    pub device: ID3D11Device,
    pub context: ID3D11DeviceContext,
    pub id: LUID,
}

impl Card {
    /// The card that shows this screen. Another one would get fewer pictures.
    pub fn of(monitor: &Monitor) -> Result<Self> {
        let adapter = adapter(monitor)?;
        // The driver's own threads starve on a busy PC, and closing the screen would wait for them for seconds.
        let alone = D3D11_CREATE_DEVICE_PREVENT_INTERNAL_THREADING_OPTIMIZATIONS;
        // Without the right card any other does, and in the end the processor can do its work.
        Self::new(adapter.as_ref(), D3D_DRIVER_TYPE_UNKNOWN, alone | D3D11_CREATE_DEVICE_VIDEO_SUPPORT)
            .or_else(|_| Self::new(adapter.as_ref(), D3D_DRIVER_TYPE_UNKNOWN, alone))
            .or_else(|_| Self::new(None, D3D_DRIVER_TYPE_HARDWARE, alone))
            .or_else(|_| Self::new(None, D3D_DRIVER_TYPE_WARP, D3D11_CREATE_DEVICE_FLAG(0)))
    }

    fn new(adapter: Option<&IDXGIAdapter>, kind: D3D_DRIVER_TYPE, extra: D3D11_CREATE_DEVICE_FLAG) -> Result<Self> {
        let (mut device, mut context) = (None, None);
        let flags = D3D11_CREATE_DEVICE_BGRA_SUPPORT | extra;
        let (d, c) = (Some(&mut device as *mut _), Some(&mut context as *mut _));
        unsafe { D3D11CreateDevice(adapter, kind, HMODULE::default(), flags, None, D3D11_SDK_VERSION, d, None, c)? };
        let (device, context): (ID3D11Device, ID3D11DeviceContext) = (device.ok_or(E_FAIL)?, context.ok_or(E_FAIL)?);
        // The encoder uses the card from its own threads.
        let _ = unsafe { context.cast::<ID3D11Multithread>()?.SetMultithreadProtected(true) };
        let card = device.cast::<IDXGIDevice>()?;
        // A game must not starve the picture.
        let _ = unsafe { card.SetGPUThreadPriority(7) };
        let id = unsafe { card.GetAdapter()?.GetDesc()?.AdapterLuid };
        Ok(Self { device, context, id })
    }

    /// Every PC has this one, even without a screen.
    #[cfg(test)]
    pub fn for_tests() -> Self {
        Self::new(None, D3D_DRIVER_TYPE_WARP, D3D11_CREATE_DEVICE_FLAG(0)).unwrap()
    }

    /// The card was removed, restarted or changed. Everything on it is gone.
    pub fn is_lost(&self) -> bool {
        unsafe { self.device.GetDeviceRemovedReason() }.is_err()
    }
}

fn adapter(monitor: &Monitor) -> Result<Option<IDXGIAdapter>> {
    let factory: IDXGIFactory1 = unsafe { CreateDXGIFactory1()? };
    let all: Vec<IDXGIAdapter> = (0..).map_while(|i| unsafe { factory.EnumAdapters(i) }.ok()).collect();
    let named = |a: &&IDXGIAdapter| unsafe { a.GetDesc() }.is_ok_and(|d| Some(d.AdapterLuid) == monitor.adapter);
    let shows = |a: &&IDXGIAdapter| {
        let mut outputs = (0..).map_while(|i| unsafe { a.EnumOutputs(i) }.ok());
        outputs.any(|o| unsafe { o.GetDesc() }.is_ok_and(|d| d.Monitor == monitor.handle))
    };
    Ok(all.iter().find(named).or_else(|| all.iter().find(shows)).cloned())
}
