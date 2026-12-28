//! Makes the picture for the encoder out of the captured screen, all on the graphics card.

use super::card::Card;
use crate::budget::{Block, BLOCK, COARSE, FINE};
use crate::motion::Lines;
use std::sync::OnceLock;
use windows::core::{Error, Interface, Result, HRESULT, PCSTR};
use windows::Win32::Foundation::E_FAIL;
use windows::Win32::Graphics::Direct3D::Fxc::{D3DCompile, D3DCOMPILE_OPTIMIZATION_LEVEL3};
use windows::Win32::Graphics::Direct3D::*;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::Media::MediaFoundation::{IMFMediaBuffer, MFCreateDXGISurfaceBuffer, MFCreateMemoryBuffer};

pub struct Paint {
    card: Card,
    shaders: Shaders,
    values: ID3D11Buffer,
    between: ID3D11SamplerState,
    /// The screen in the size of the result, unless the captured one has it already.
    smaller: Option<Layer>,
    look: Layer,
    look_copy: ID3D11Texture2D,
    lines: Layer,
    lines_copy: ID3D11Texture2D,
    /// The last picture and room for the next one.
    pictures: [Picture; 2],
    current: usize,
    copy: ID3D11Texture2D,
    /// The current picture in ordinary memory, if somebody asked for that.
    memory: Option<IMFMediaBuffer>,
    size: (u32, u32),
}

struct Shaders {
    whole: ID3D11VertexShader,
    smaller: ID3D11PixelShader,
    brightness: ID3D11PixelShader,
    colour: ID3D11PixelShader,
    look: ID3D11PixelShader,
    lines: ID3D11PixelShader,
}

/// Something that can be painted on and then read.
struct Layer {
    texture: ID3D11Texture2D,
    paint: ID3D11RenderTargetView,
    read: ID3D11ShaderResourceView,
}

/// A picture as encoders take it: brightness for every pixel, colour for every four.
struct Picture {
    texture: ID3D11Texture2D,
    brightness: ID3D11RenderTargetView,
    colour: ID3D11RenderTargetView,
}

/// The same as `Values` in the shaders.
#[repr(C)]
struct Values {
    scale: [f32; 2],
    source: [u32; 2],
    size: [u32; 2],
    white: f32,
    unused: f32,
}

impl Paint {
    pub fn new(card: &Card, source: (u32, u32), size: (u32, u32), white: Option<f32>) -> Result<Self> {
        let device = &card.device;
        unsafe {
            let clamp = D3D11_TEXTURE_ADDRESS_CLAMP;
            let description = D3D11_SAMPLER_DESC {
                Filter: D3D11_FILTER_MIN_MAG_LINEAR_MIP_POINT,
                AddressU: clamp,
                AddressV: clamp,
                AddressW: clamp,
                ..Default::default()
            };
            let between = made(|s| device.CreateSamplerState(&description, Some(s)))?;
            let ready = source == size && white.is_none();
            let (look_size, look_format) = (blocks(size), DXGI_FORMAT_R32G32_UINT);
            let (lines_size, lines_format) = (lines(size), DXGI_FORMAT_R8_UNORM);
            Ok(Self {
                card: card.clone(),
                shaders: Shaders::new(device)?,
                values: Values::new(source, size, white).buffer(device)?,
                between,
                smaller: if ready { None } else { Some(Layer::new(device, size, DXGI_FORMAT_R10G10B10A2_UNORM)?) },
                look: Layer::new(device, look_size, look_format)?,
                look_copy: texture(device, look_size, look_format, None)?,
                lines: Layer::new(device, lines_size, lines_format)?,
                lines_copy: texture(device, lines_size, lines_format, None)?,
                pictures: [Picture::new(device, size)?, Picture::new(device, size)?],
                current: 0,
                copy: texture(device, size, DXGI_FORMAT_NV12, None)?,
                memory: None,
                size,
            })
        }
    }

    /// Paints the next picture and finds out what is in it. The captured
    /// screen is no longer needed afterwards.
    pub fn draw(&self, screen: &ID3D11Texture2D) -> Result<Vec<Block>> {
        unsafe {
            let (Card { device, context: c, .. }, shaders) = (&self.card, &self.shaders);
            c.IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
            c.VSSetShader(&shaders.whole, None);
            c.PSSetConstantBuffers(0, Some(&[Some(self.values.clone())]));
            c.PSSetSamplers(0, Some(&[Some(self.between.clone())]));
            let screen = made(|v| device.CreateShaderResourceView(screen, None, Some(v)))?;
            let image = match &self.smaller {
                Some(layer) => {
                    pass(c, &shaders.smaller, &screen, &layer.paint, self.size);
                    &layer.read
                }
                None => &screen,
            };
            pass(c, &shaders.look, image, &self.look.paint, blocks(self.size));
            c.CopyResource(&self.look_copy, &self.look.texture);
            pass(c, &shaders.lines, image, &self.lines.paint, lines(self.size));
            c.CopyResource(&self.lines_copy, &self.lines.texture);
            let next = &self.pictures[1 - self.current];
            pass(c, &shaders.brightness, image, &next.brightness, self.size);
            pass(c, &shaders.colour, image, &next.colour, (self.size.0 / 2, self.size.1 / 2));
            c.ClearState();
            self.found()
        }
    }

    /// The last painted picture line by line.
    pub fn lines(&self) -> Result<Lines> {
        let (height, columns) = (self.size.1 as usize, lines(self.size).1 as usize);
        let mut light = Vec::with_capacity(height * columns);
        unsafe {
            read(&self.card.context, &self.lines_copy, |from, step| {
                for column in 0..columns {
                    light.extend_from_slice(std::slice::from_raw_parts(from.add(column * step), height));
                }
            })?;
        }
        Ok(Lines { light, height })
    }

    /// The last painted picture is now the current one.
    pub fn accept(&mut self) {
        self.current = 1 - self.current;
        self.memory = None;
    }

    /// The current picture, on the graphics card or in ordinary memory.
    pub fn picture(&mut self, in_memory: bool) -> Result<IMFMediaBuffer> {
        let texture = &self.pictures[self.current].texture;
        if !in_memory {
            unsafe {
                let buffer = MFCreateDXGISurfaceBuffer(&ID3D11Texture2D::IID, texture, 0, false)?;
                buffer.SetCurrentLength(self.length())?;
                return Ok(buffer);
            }
        }
        if let Some(buffer) = &self.memory {
            return Ok(buffer.clone());
        }
        let buffer = unsafe {
            self.card.context.CopyResource(&self.copy, texture);
            let buffer = MFCreateMemoryBuffer(self.length())?;
            let mut to = std::ptr::null_mut();
            buffer.Lock(&mut to, None, None)?;
            let width = self.size.0 as usize;
            let done = read(&self.card.context, &self.copy, |from, step| {
                for line in 0..self.size.1 as usize * 3 / 2 {
                    std::ptr::copy_nonoverlapping(from.add(line * step), to.add(line * width), width);
                }
            });
            buffer.Unlock()?;
            done?;
            buffer.SetCurrentLength(self.length())?;
            buffer
        };
        self.memory = Some(buffer.clone());
        Ok(buffer)
    }

    /// Bytes in a picture.
    fn length(&self) -> u32 {
        self.size.0 * self.size.1 * 3 / 2
    }

    /// Waits until the graphics card is done and returns what it found.
    unsafe fn found(&self) -> Result<Vec<Block>> {
        let (columns, rows) = blocks(self.size);
        let mut found = Vec::with_capacity((columns * rows) as usize);
        read(&self.card.context, &self.look_copy, |from, step| {
            for row in 0..rows as usize {
                let line = from.add(row * step) as *const [u32; 2];
                for column in 0..columns as usize {
                    let [print, detail] = *line.add(column);
                    found.push(Block { print, fine: detail as u16, coarse: (detail >> 16) as u16 });
                }
            }
        })?;
        Ok(found)
    }
}

impl Values {
    fn new(source: (u32, u32), size: (u32, u32), white: Option<f32>) -> Self {
        Self {
            scale: [source.0 as f32 / size.0 as f32, source.1 as f32 / size.1 as f32],
            source: source.into(),
            size: size.into(),
            white: white.unwrap_or(0.0),
            unused: 0.0,
        }
    }

    unsafe fn buffer(&self, device: &ID3D11Device) -> Result<ID3D11Buffer> {
        let start = D3D11_SUBRESOURCE_DATA { pSysMem: self as *const _ as *const _, ..Default::default() };
        let description = D3D11_BUFFER_DESC {
            ByteWidth: size_of::<Self>() as u32,
            Usage: D3D11_USAGE_IMMUTABLE,
            BindFlags: D3D11_BIND_CONSTANT_BUFFER.0 as u32,
            ..Default::default()
        };
        made(|b| device.CreateBuffer(&description, Some(&start), Some(b)))
    }
}

/// The part of the captured screen between left, top, right and bottom, in this size. Every pixel has four bytes:
/// blue, green, red and one without a meaning.
pub fn photo(
    card: &Card,
    screen: &ID3D11Texture2D,
    [left, top, right, bottom]: [u32; 4],
    size: (u32, u32),
    white: Option<f32>,
) -> Result<Vec<u8>> {
    let (Card { device, context: c, .. }, source) = (card, (right - left, bottom - top));
    let (width, height) = (size.0 as usize * 4, size.1 as usize);
    let mut pixels = Vec::with_capacity(width * height);
    unsafe {
        let mut captured = D3D11_TEXTURE2D_DESC::default();
        screen.GetDesc(&mut captured);
        let part = texture(device, source, captured.Format, Some(D3D11_BIND_SHADER_RESOURCE))?;
        let area = D3D11_BOX { left, top, front: 0, right, bottom, back: 1 };
        c.CopySubresourceRegion(&part, 0, 0, 0, 0, screen, 0, Some(&area));
        let part = made(|v| device.CreateShaderResourceView(&part, None, Some(v)))?;
        let (shaders, format) = (Shaders::new(device)?, DXGI_FORMAT_B8G8R8A8_UNORM);
        let (result, copy) = (Layer::new(device, size, format)?, texture(device, size, format, None)?);
        c.IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
        c.VSSetShader(&shaders.whole, None);
        c.PSSetConstantBuffers(0, Some(&[Some(Values::new(source, size, white).buffer(device)?)]));
        pass(c, &shaders.smaller, &part, &result.paint, size);
        c.CopyResource(&copy, &result.texture);
        c.ClearState();
        read(c, &copy, |from, step| {
            for line in 0..height {
                pixels.extend_from_slice(std::slice::from_raw_parts(from.add(line * step), width));
            }
        })?;
    }
    Ok(pixels)
}

/// Paints everything on `to`, which has this size, with what `shader` makes out of `from`.
unsafe fn pass(
    c: &ID3D11DeviceContext,
    shader: &ID3D11PixelShader,
    from: &ID3D11ShaderResourceView,
    to: &ID3D11RenderTargetView,
    size: (u32, u32),
) {
    // What was painted before must be let go before it can be read.
    c.OMSetRenderTargets(Some(&[Some(to.clone())]), None);
    c.PSSetShaderResources(0, Some(&[Some(from.clone())]));
    let area = D3D11_VIEWPORT { Width: size.0 as f32, Height: size.1 as f32, MaxDepth: 1.0, ..Default::default() };
    c.RSSetViewports(Some(&[area]));
    c.PSSetShader(shader, None);
    c.Draw(3, 0);
    c.PSSetShaderResources(0, Some(&[None]));
}

/// Gives `look` the start of the first line and the distance between two lines.
unsafe fn read(c: &ID3D11DeviceContext, texture: &ID3D11Texture2D, look: impl FnOnce(*const u8, usize)) -> Result<()> {
    let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
    c.Map(texture, 0, D3D11_MAP_READ, 0, Some(&mut mapped))?;
    look(mapped.pData as *const u8, mapped.RowPitch as usize);
    c.Unmap(texture, 0);
    Ok(())
}

/// How many blocks cover a picture.
fn blocks(size: (u32, u32)) -> (u32, u32) {
    (size.0.div_ceil(BLOCK), size.1.div_ceil(BLOCK))
}

/// The size of the picture with the brightness of all lines. It lies on its side: every column of blocks is a line.
fn lines(size: (u32, u32)) -> (u32, u32) {
    (size.1, size.0.div_ceil(BLOCK))
}

/// Runs a function that creates one thing and gives the thing.
fn made<T>(create: impl FnOnce(*mut Option<T>) -> Result<()>) -> Result<T> {
    let mut thing = None;
    create(&mut thing)?;
    thing.ok_or_else(|| E_FAIL.into())
}

/// A texture to paint on, or without `paint` one that the processor can read.
unsafe fn texture(
    device: &ID3D11Device,
    size: (u32, u32),
    format: DXGI_FORMAT,
    paint: Option<D3D11_BIND_FLAG>,
) -> Result<ID3D11Texture2D> {
    let description = D3D11_TEXTURE2D_DESC {
        Width: size.0,
        Height: size.1,
        MipLevels: 1,
        ArraySize: 1,
        Format: format,
        SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
        Usage: if paint.is_some() { D3D11_USAGE_DEFAULT } else { D3D11_USAGE_STAGING },
        BindFlags: paint.map_or(0, |flags| flags.0 as u32),
        CPUAccessFlags: if paint.is_some() { 0 } else { D3D11_CPU_ACCESS_READ.0 as u32 },
        MiscFlags: 0,
    };
    made(|t| device.CreateTexture2D(&description, None, Some(t)))
}

impl Layer {
    unsafe fn new(device: &ID3D11Device, size: (u32, u32), format: DXGI_FORMAT) -> Result<Self> {
        let texture = texture(device, size, format, Some(D3D11_BIND_RENDER_TARGET | D3D11_BIND_SHADER_RESOURCE))?;
        Ok(Self {
            paint: made(|v| device.CreateRenderTargetView(&texture, None, Some(v)))?,
            read: made(|v| device.CreateShaderResourceView(&texture, None, Some(v)))?,
            texture,
        })
    }
}

impl Picture {
    unsafe fn new(device: &ID3D11Device, size: (u32, u32)) -> Result<Self> {
        let texture = texture(device, size, DXGI_FORMAT_NV12, Some(D3D11_BIND_RENDER_TARGET))?;
        // The format decides which of the two parts is painted.
        let part = |format| {
            let description = D3D11_RENDER_TARGET_VIEW_DESC {
                Format: format,
                ViewDimension: D3D11_RTV_DIMENSION_TEXTURE2D,
                ..Default::default()
            };
            made(|v| device.CreateRenderTargetView(&texture, Some(&description), Some(v)))
        };
        Ok(Self { brightness: part(DXGI_FORMAT_R8_UNORM)?, colour: part(DXGI_FORMAT_R8G8_UNORM)?, texture })
    }
}

impl Shaders {
    fn new(device: &ID3D11Device) -> Result<Self> {
        let pixel = |name| made(|s| unsafe { device.CreatePixelShader(compiled(name)?, None, Some(s)) });
        Ok(Self {
            whole: made(|s| unsafe { device.CreateVertexShader(compiled("whole")?, None, Some(s)) })?,
            smaller: pixel("smaller")?,
            brightness: pixel("brightness")?,
            colour: pixel("colour")?,
            look: pixel("look")?,
            lines: pixel("lines")?,
        })
    }
}

type Compiled = Vec<(&'static str, Vec<u8>)>;

/// The shaders are the same for every screen, so they are translated only once.
fn compiled(name: &str) -> Result<&'static [u8]> {
    static ALL: OnceLock<std::result::Result<Compiled, HRESULT>> = OnceLock::new();
    let all = ALL.get_or_init(|| {
        let step = |quality: u8| 0.625 * (f32::from(quality) / 6.0).exp2();
        let source = format!(
            "#define BLOCK {BLOCK}\n#define FINE_STEP {:.4}\n#define COARSE_STEP {:.4}\n{}",
            step(FINE),
            step(COARSE),
            include_str!("shaders.hlsl")
        );
        ["whole", "smaller", "brightness", "colour", "look", "lines"]
            .into_iter()
            .map(|name| compile(&source, name).map(|code| (name, code)).map_err(|e| e.code()))
            .collect()
    });
    let all = all.as_ref().map_err(|code| Error::from(*code))?;
    all.iter().find(|(n, _)| *n == name).map(|(_, code)| code.as_slice()).ok_or_else(|| E_FAIL.into())
}

fn compile(source: &str, name: &str) -> Result<Vec<u8>> {
    let entry = format!("{name}\0");
    let target = if name == "whole" { "vs_4_0\0" } else { "ps_4_0\0" };
    let (mut code, mut messages) = (None, None);
    unsafe {
        D3DCompile(
            source.as_ptr() as *const _,
            source.len(),
            None,
            None,
            None,
            PCSTR(entry.as_ptr()),
            PCSTR(target.as_ptr()),
            D3DCOMPILE_OPTIMIZATION_LEVEL3,
            0,
            &mut code,
            Some(&mut messages),
        )?;
        let code: ID3DBlob = code.ok_or(E_FAIL)?;
        Ok(std::slice::from_raw_parts(code.GetBufferPointer() as *const u8, code.GetBufferSize()).to_vec())
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;

    pub type Colour = [f64; 3];

    /// A captured screen. On a bright one the numbers are amounts of light, otherwise ordinary sRGB.
    pub fn screen(
        card: &Card,
        size: (u32, u32),
        white: Option<f32>,
        colour: impl Fn(u32, u32) -> Colour,
    ) -> ID3D11Texture2D {
        let light = |c: f64| if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) };
        let mut bytes = vec![];
        for (x, y) in (0..size.1).flat_map(|y| (0..size.0).map(move |x| (x, y))) {
            let [r, g, b] = colour(x, y);
            match white {
                Some(w) => bytes.extend([r, g, b, 1.0].iter().flat_map(|c| (light(*c) as f32 * w).to_le_bytes())),
                None => bytes.extend([b, g, r, 1.0].map(|c| (c * 255.0).round() as u8)),
            }
        }
        let description = D3D11_TEXTURE2D_DESC {
            Width: size.0,
            Height: size.1,
            MipLevels: 1,
            ArraySize: 1,
            Format: if white.is_some() { DXGI_FORMAT_R32G32B32A32_FLOAT } else { DXGI_FORMAT_B8G8R8A8_UNORM },
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            BindFlags: D3D11_BIND_SHADER_RESOURCE.0 as u32,
            ..Default::default()
        };
        let start = D3D11_SUBRESOURCE_DATA {
            pSysMem: bytes.as_ptr() as *const _,
            SysMemPitch: bytes.len() as u32 / size.1,
            SysMemSlicePitch: 0,
        };
        made(|t| unsafe { card.device.CreateTexture2D(&description, Some(&start), Some(t)) }).unwrap()
    }

    /// Paints a screen in this size. Returns the bytes for the encoder and what was found.
    fn painted(
        source: (u32, u32),
        size: (u32, u32),
        white: Option<f32>,
        colour: impl Fn(u32, u32) -> Colour,
    ) -> (Vec<u8>, Vec<Block>) {
        let card = Card::for_tests();
        let mut paint = Paint::new(&card, source, size, white).unwrap();
        let blocks = paint.draw(&screen(&card, source, white, colour)).unwrap();
        paint.accept();
        let buffer = paint.picture(true).unwrap();
        let (mut start, mut length) = (std::ptr::null_mut(), 0);
        unsafe {
            buffer.Lock(&mut start, None, Some(&mut length)).unwrap();
            (std::slice::from_raw_parts(start, length as usize).to_vec(), blocks)
        }
    }

    /// Brightness and the two colour numbers as BT.709 defines them, in limited range.
    fn numbers([r, g, b]: Colour) -> [f64; 3] {
        let y = 0.2126 * r + 0.7152 * g + 0.0722 * b;
        [16.0 + 219.0 * y, 128.0 + 224.0 * (b - y) / 1.8556, 128.0 + 224.0 * (r - y) / 1.5748]
    }

    /// The three numbers that belong to a pixel.
    fn at(picture: &[u8], (w, h): (u32, u32), (x, y): (u32, u32)) -> [f64; 3] {
        let colour = (w * h + y / 2 * w + x / 2 * 2) as usize;
        [(y * w + x) as usize, colour, colour + 1].map(|i| f64::from(picture[i]))
    }

    fn assert_close(found: [f64; 3], expected: [f64; 3], what: &str) {
        let near = found.iter().zip(expected).all(|(a, b)| (a - b).abs() <= 1.0);
        assert!(near, "{what}: {found:?} instead of {expected:?}");
    }

    const STRIPES: [Colour; 8] = [
        [1.0, 0.0, 0.0],
        [0.0, 1.0, 0.0],
        [0.0, 0.0, 1.0],
        [1.0, 1.0, 1.0],
        [0.0, 0.0, 0.0],
        [0.5, 0.5, 0.5],
        [0.08, 0.16, 0.24],
        [1.0, 0.5, 0.0],
    ];

    fn stripes(width: u32) -> impl Fn(u32, u32) -> Colour {
        move |x, _| STRIPES[(x * 8 / width) as usize]
    }

    #[test]
    fn colours_come_out_as_the_encoder_expects_them() {
        let bright = [None, Some(1.0), Some(2.5), Some(6.0)];
        for ((source, size), white) in [((128, 32), (128, 32)), ((256, 128), (128, 64))]
            .into_iter()
            .flat_map(|sizes| bright.map(|white| (sizes, white)))
        {
            let (picture, _) = painted(source, size, white, stripes(source.0));
            assert_eq!(picture.len() as u32, size.0 * size.1 * 3 / 2);
            for (i, colour) in STRIPES.into_iter().enumerate() {
                let middle = (i as u32 * 16 + 8, size.1 / 2);
                assert_close(at(&picture, size, middle), numbers(colour), &format!("{white:?} {source:?} {colour:?}"));
            }
        }
    }

    #[test]
    fn light_brighter_than_white_stays_bright_and_keeps_its_hue() {
        // Here 2 means almost five times the light of an ordinary white window.
        let glow = |colour: Colour| {
            let (picture, _) = painted((32, 32), (32, 32), Some(1.0), move |_, _| colour);
            at(&picture, (32, 32), (16, 16))
        };
        assert_close(glow([2.0, 2.0, 2.0]), numbers([1.0; 3]), "white");
        let (red, plain) = (glow([2.0, 0.0, 0.0]), numbers([1.0, 0.0, 0.0]));
        assert!(red[0] > plain[0] && red[2] > 180.0, "{red:?} instead of something like {plain:?}");
    }

    #[test]
    fn a_smaller_picture_averages_exactly_what_it_covers() {
        // Single black and white lines are the hardest case.
        let line = |x: u32| f64::from(x % 2);
        let (picture, _) = painted((96, 48), (64, 32), None, |x, _| [line(x); 3]);
        for x in 0..64 {
            let (from, to) = (f64::from(x) * 1.5, f64::from(x) * 1.5 + 1.5);
            let share = |s: u32| (to.min(f64::from(s) + 1.0) - from.max(f64::from(s))).max(0.0);
            let average = (0..96).map(|s| line(s) * share(s)).sum::<f64>() / 1.5;
            assert_close(at(&picture, (64, 32), (x, 7)), numbers([average; 3]), &format!("column {x}"));
        }
    }

    #[test]
    fn a_photo_shows_the_part_in_its_colours() {
        let (card, size) = (Card::for_tests(), (256, 128));
        for white in [None, Some(2.5)] {
            let screen = screen(&card, size, white, stripes(size.0));
            // The middle four of the eight stripes: smaller, as large as they are, and larger.
            for (width, height) in [(64, 32), (128, 64), (384, 192)] {
                let photo = photo(&card, &screen, [64, 32, 192, 96], (width, height), white).unwrap();
                assert_eq!(photo.len() as u32, width * height * 4);
                for (i, [r, g, b]) in STRIPES[2..6].iter().enumerate() {
                    let middle = ((height / 2 * width + (i as u32 * 2 + 1) * width / 8) * 4) as usize;
                    let found = [photo[middle], photo[middle + 1], photo[middle + 2]].map(f64::from);
                    assert_close(found, [b * 255.0, g * 255.0, r * 255.0], &format!("{white:?} {width} {i}"));
                }
            }
        }
    }

    #[test]
    fn a_single_pixel_changes_only_its_block() {
        // Neither side is a multiple of the block, so the last ones are smaller.
        for (source, size, spot) in [((100, 70), (100, 70), (99, 69)), ((200, 140), (100, 70), (198, 138))] {
            let plain = move |_, _| [0.5; 3];
            let one = move |x, y| if (x, y) == spot { [0.52, 0.5, 0.5] } else { [0.5; 3] };
            let ((_, before), (_, same), (_, after)) =
                (painted(source, size, None, plain), painted(source, size, None, plain), painted(source, size, None, one));
            assert_eq!((before.len(), &before), (4 * 3, &same));
            let changed: Vec<usize> = (0..12).filter(|i| before[*i].print != after[*i].print).collect();
            assert_eq!(changed, [11]);
        }
    }

    #[test]
    fn every_line_of_a_block_has_its_brightness() {
        let (card, size) = (Card::for_tests(), (100, 70));
        let paint = Paint::new(&card, size, size, None).unwrap();
        // The left half of every block is black, the right one gets brighter from line to line.
        let colour = |x, y| if x % BLOCK < BLOCK / 2 { [0.0; 3] } else { [f64::from(y) / 100.0; 3] };
        paint.draw(&screen(&card, size, None, colour)).unwrap();
        let lines = paint.lines().unwrap();
        assert_eq!((lines.height, lines.light.len()), (70, 4 * 70));
        for (i, light) in lines.light.into_iter().enumerate() {
            let (column, line) = (i / 70, i % 70);
            // The last block goes on with the last pixel of the picture, which is black.
            let expected = if column == 3 { 0.0 } else { 255.0 * line as f64 / 100.0 / 2.0 };
            assert!((f64::from(light) - expected).abs() <= 1.5, "column {column}, line {line}: {light}");
        }
    }

    #[test]
    fn detail_grows_with_what_there_is_to_see() {
        let of = |colour: fn(u32, u32) -> Colour| painted((32, 32), (32, 32), None, colour).1[0];
        let flat = of(|_, _| [0.7; 3]);
        let soft = of(|x, _| [f64::from(x) / 100.0; 3]);
        let text = of(|x, y| [f64::from((x / 2 + y / 3) % 2); 3]);
        assert_eq!((flat.fine, flat.coarse), (0, 0));
        assert!(soft.fine > 0 && soft.fine < text.fine && soft.coarse < text.coarse, "{soft:?} {text:?}");
        assert!(text.coarse < text.fine);
    }
}
