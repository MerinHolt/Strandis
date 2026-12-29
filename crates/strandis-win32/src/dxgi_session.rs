//! DXGI Desktop Duplication session setup and texture readback.
//!
//! `DxgiSession` owns the D3D11 device/context, the output duplication and
//! the staging/backup textures. Frame acquisition and cursor handling live in
//! the sibling `dxgi` module.

use crate::error::CaptureError;
use crate::monitor::Rect;
use crate::surface::DibSurface;
use std::slice;
use windows::core::{IUnknown, Interface, HRESULT};
use windows::Win32::Foundation::HMODULE;
use windows::Win32::Graphics::Direct3D::{
    D3D_DRIVER_TYPE, D3D_DRIVER_TYPE_UNKNOWN, D3D_DRIVER_TYPE_WARP, D3D_FEATURE_LEVEL,
    D3D_FEATURE_LEVEL_10_0, D3D_FEATURE_LEVEL_10_1, D3D_FEATURE_LEVEL_11_0, D3D_FEATURE_LEVEL_11_1,
};
use windows::Win32::Graphics::Direct3D11::{
    D3D11CreateDevice, ID3D11Device, ID3D11DeviceContext, ID3D11Resource, ID3D11Texture2D,
    D3D11_CPU_ACCESS_READ, D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_MAPPED_SUBRESOURCE,
    D3D11_MAP_READ, D3D11_SDK_VERSION, D3D11_TEXTURE2D_DESC, D3D11_USAGE_DEFAULT,
    D3D11_USAGE_STAGING,
};
use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_MODE_ROTATION_IDENTITY, DXGI_SAMPLE_DESC,
};
use windows::Win32::Graphics::Dxgi::{
    CreateDXGIFactory1, IDXGIAdapter, IDXGIAdapter1, IDXGIFactory1, IDXGIOutput1,
    IDXGIOutputDuplication, DXGI_ERROR_ACCESS_LOST, DXGI_ERROR_DEVICE_REMOVED,
    DXGI_ERROR_DEVICE_RESET, DXGI_ERROR_NOT_CURRENTLY_AVAILABLE, DXGI_ERROR_UNSUPPORTED,
    DXGI_OUTPUT_DESC,
};

const E_FAIL_CODE: u32 = 0x8000_4005;

fn hresult_code(error: &windows::core::Error) -> u32 {
    error.code().0 as u32
}

pub(crate) fn dxgi_error(context: &str, error: windows::core::Error) -> CaptureError {
    CaptureError::Dxgi(format!(
        "{context} failed (hresult 0x{:08X})",
        hresult_code(&error)
    ))
}

pub(crate) fn is_lost(code: HRESULT) -> bool {
    code == DXGI_ERROR_ACCESS_LOST
        || code == DXGI_ERROR_DEVICE_REMOVED
        || code == DXGI_ERROR_DEVICE_RESET
}

pub(crate) struct DxgiSession {
    _device: ID3D11Device,
    pub(crate) context: ID3D11DeviceContext,
    pub(crate) duplication: IDXGIOutputDuplication,
    staging: ID3D11Resource,
    backup: ID3D11Resource,
}

impl DxgiSession {
    pub(crate) fn open(rect: Rect, width: u32, height: u32) -> Result<Self, CaptureError> {
        let factory: IDXGIFactory1 = unsafe { CreateDXGIFactory1() }
            .map_err(|error| dxgi_error("CreateDXGIFactory1", error))?;
        let (adapter, output) = find_primary_output(&factory, rect)?;
        let (device, context) = create_device(&adapter)?;
        let device_unknown: IUnknown = device
            .cast()
            .map_err(|error| dxgi_error("ID3D11Device as IUnknown", error))?;
        let duplication = unsafe { output.DuplicateOutput(&device_unknown) }.map_err(|error| {
            let code = error.code();
            let message = format!("DuplicateOutput failed (hresult 0x{:08X})", code.0 as u32);
            if code == DXGI_ERROR_UNSUPPORTED
                || code == DXGI_ERROR_NOT_CURRENTLY_AVAILABLE
                || code == DXGI_ERROR_ACCESS_LOST
            {
                CaptureError::DxgiUnavailable(message)
            } else {
                CaptureError::Dxgi(message)
            }
        })?;
        let dupl_desc = unsafe { duplication.GetDesc() };
        if dupl_desc.Rotation != DXGI_MODE_ROTATION_IDENTITY {
            return Err(CaptureError::DxgiUnavailable(format!(
                "desktop duplication rotation {:?} is not identity",
                dupl_desc.Rotation
            )));
        }
        let desktop_width = dupl_desc.ModeDesc.Width;
        let desktop_height = dupl_desc.ModeDesc.Height;
        if desktop_width == 0 || desktop_height == 0 {
            return Err(CaptureError::DxgiUnavailable(
                "desktop duplication reported a zero-sized mode".to_string(),
            ));
        }
        if desktop_width < width || desktop_height < height {
            return Err(CaptureError::DxgiUnavailable(format!(
                "desktop {desktop_width}x{desktop_height} is smaller than capture {width}x{height}"
            )));
        }
        let staging_desc = D3D11_TEXTURE2D_DESC {
            Width: desktop_width,
            Height: desktop_height,
            MipLevels: 1,
            ArraySize: 1,
            Format: DXGI_FORMAT_B8G8R8A8_UNORM,
            SampleDesc: DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
            Usage: D3D11_USAGE_STAGING,
            BindFlags: 0,
            CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32,
            MiscFlags: 0,
        };
        let mut backup_desc = staging_desc;
        backup_desc.Usage = D3D11_USAGE_DEFAULT;
        backup_desc.CPUAccessFlags = 0;
        let staging = create_texture_resource(&device, &staging_desc, "staging")?;
        let backup = create_texture_resource(&device, &backup_desc, "backup")?;
        Ok(Self {
            _device: device,
            context,
            duplication,
            staging,
            backup,
        })
    }

    pub(crate) fn backup_from(&self, source: &ID3D11Resource) {
        unsafe { self.context.CopyResource(&self.backup, source) };
    }

    pub(crate) fn copy_into(
        &self,
        source: &ID3D11Resource,
        surface: &mut DibSurface,
        width: u32,
        height: u32,
    ) -> Result<(), CaptureError> {
        unsafe { self.context.CopyResource(&self.staging, source) };
        self.read_staging(surface, width, height)
    }

    pub(crate) fn restore_backup(
        &self,
        surface: &mut DibSurface,
        width: u32,
        height: u32,
    ) -> Result<(), CaptureError> {
        self.copy_into(&self.backup, surface, width, height)
    }

    fn read_staging(
        &self,
        surface: &mut DibSurface,
        width: u32,
        height: u32,
    ) -> Result<(), CaptureError> {
        let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
        if let Err(error) = unsafe {
            self.context.Map(
                &self.staging,
                0,
                D3D11_MAP_READ,
                0,
                Some(&mut mapped as *mut _),
            )
        } {
            let code = error.code();
            let message = format!("Map(staging) failed (hresult 0x{:08X})", code.0 as u32);
            return Err(if is_lost(code) {
                CaptureError::DxgiUnavailable(message)
            } else {
                CaptureError::Dxgi(message)
            });
        }
        let copied = copy_mapped(&mapped, surface, width, height);
        unsafe { self.context.Unmap(&self.staging, 0) };
        copied
    }
}

fn find_primary_output(
    factory: &IDXGIFactory1,
    rect: Rect,
) -> Result<(IDXGIAdapter1, IDXGIOutput1), CaptureError> {
    let mut adapter_index = 0u32;
    loop {
        let adapter = match unsafe { factory.EnumAdapters1(adapter_index) } {
            Ok(adapter) => adapter,
            Err(_) => break,
        };
        let mut output_index = 0u32;
        loop {
            let output = match unsafe { adapter.EnumOutputs(output_index) } {
                Ok(output) => output,
                Err(_) => break,
            };
            output_index += 1;
            let desc: DXGI_OUTPUT_DESC = match unsafe { output.GetDesc() } {
                Ok(desc) => desc,
                Err(_) => continue,
            };
            let coords = desc.DesktopCoordinates;
            let matches = desc.AttachedToDesktop.as_bool()
                && coords.left == rect.left
                && coords.top == rect.top
                && coords.right == rect.right
                && coords.bottom == rect.bottom;
            if !matches {
                continue;
            }
            if desc.Rotation != DXGI_MODE_ROTATION_IDENTITY {
                return Err(CaptureError::DxgiUnavailable(format!(
                    "primary output rotation {:?} is not identity",
                    desc.Rotation
                )));
            }
            let output1: IDXGIOutput1 = output
                .cast()
                .map_err(|error| dxgi_error("IDXGIOutput as IDXGIOutput1", error))?;
            return Ok((adapter, output1));
        }
        adapter_index += 1;
    }
    Err(CaptureError::DxgiUnavailable(format!(
        "no attached DXGI output matches rect ({},{})..({},{})",
        rect.left, rect.top, rect.right, rect.bottom
    )))
}

fn create_device(
    adapter: &IDXGIAdapter1,
) -> Result<(ID3D11Device, ID3D11DeviceContext), CaptureError> {
    let adapter_base: IDXGIAdapter = adapter
        .cast()
        .map_err(|error| dxgi_error("IDXGIAdapter1 as IDXGIAdapter", error))?;
    let levels = [
        D3D_FEATURE_LEVEL_11_1,
        D3D_FEATURE_LEVEL_11_0,
        D3D_FEATURE_LEVEL_10_1,
        D3D_FEATURE_LEVEL_10_0,
    ];
    // D3D11 requires D3D_DRIVER_TYPE_UNKNOWN when an explicit adapter is
    // supplied; WARP is created without an adapter.
    match try_create_device(&adapter_base, D3D_DRIVER_TYPE_UNKNOWN, &levels) {
        Ok(created) => Ok(created),
        Err(hardware_code) => {
            match try_create_device(None::<&IDXGIAdapter>, D3D_DRIVER_TYPE_WARP, &levels) {
                Ok(created) => Ok(created),
                Err(warp_code) => Err(CaptureError::Dxgi(format!(
                    "D3D11CreateDevice failed (hardware 0x{hardware_code:08X}, WARP 0x{warp_code:08X})"
                ))),
            }
        }
    }
}

fn try_create_device<P0>(
    adapter: P0,
    driver: D3D_DRIVER_TYPE,
    levels: &[D3D_FEATURE_LEVEL],
) -> Result<(ID3D11Device, ID3D11DeviceContext), u32>
where
    P0: windows::core::Param<IDXGIAdapter>,
{
    let mut device: Option<ID3D11Device> = None;
    let mut context: Option<ID3D11DeviceContext> = None;
    let mut chosen = D3D_FEATURE_LEVEL_11_0;
    unsafe {
        D3D11CreateDevice(
            adapter,
            driver,
            HMODULE::default(),
            D3D11_CREATE_DEVICE_BGRA_SUPPORT,
            Some(levels),
            D3D11_SDK_VERSION,
            Some(&mut device as *mut _),
            Some(&mut chosen as *mut _),
            Some(&mut context as *mut _),
        )
    }
    .map_err(|error| hresult_code(&error))?;
    match (device, context) {
        (Some(device), Some(context)) => Ok((device, context)),
        _ => Err(E_FAIL_CODE),
    }
}

fn create_texture_resource(
    device: &ID3D11Device,
    desc: &D3D11_TEXTURE2D_DESC,
    label: &str,
) -> Result<ID3D11Resource, CaptureError> {
    let mut texture: Option<ID3D11Texture2D> = None;
    unsafe { device.CreateTexture2D(desc, None, Some(&mut texture as *mut _)) }.map_err(
        |error| {
            CaptureError::Dxgi(format!(
                "CreateTexture2D({label}) failed (hresult 0x{:08X})",
                hresult_code(&error)
            ))
        },
    )?;
    let texture = texture.ok_or_else(|| {
        CaptureError::Dxgi(format!("CreateTexture2D({label}) returned no texture"))
    })?;
    texture
        .cast()
        .map_err(|error| dxgi_error("ID3D11Texture2D as ID3D11Resource", error))
}

fn copy_mapped(
    mapped: &D3D11_MAPPED_SUBRESOURCE,
    surface: &mut DibSurface,
    width: u32,
    height: u32,
) -> Result<(), CaptureError> {
    if mapped.pData.is_null() {
        return Err(CaptureError::Dxgi(
            "mapped staging texture has a null pointer".to_string(),
        ));
    }
    let row_pitch = mapped.RowPitch as usize;
    let needed = row_pitch
        .checked_mul(height as usize)
        .ok_or(CaptureError::InvalidPitch {
            row_pitch,
            row_bytes: width as usize * 4,
        })?;
    let source = unsafe { slice::from_raw_parts(mapped.pData.cast::<u8>(), needed) };
    copy_packed_rows(source, row_pitch, surface.pixels_mut(), width, height)
}

use crate::surface::copy_packed_rows;
