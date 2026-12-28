//! Carte graphique de la marée : les passes de `tide.glsl` et `show.glsl`, traduites et compilées
//! par `build.rs`, et les images où elles s'écrivent. Aucun choix d'animation ici (voir `show`).

use std::cell::RefCell;
use std::collections::HashMap;
use std::ptr;

use windows::Win32::Foundation::RECT;
use windows::Win32::Graphics::Direct3D::D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::Graphics::Dxgi::*;
use windows::core::{Error, Interface, Result};

/// Un effet compilé. `uniforms` : nom, première ligne du tampon, largeur, nombre.
pub struct Shader {
    name: &'static str,
    code: &'static [u8],
    uniforms: &'static [(&'static str, usize, usize, usize)],
    textures: &'static [&'static str],
    rows: usize,
}

pub mod passes {
    use super::Shader;
    include!(concat!(env!("OUT_DIR"), "/tide.rs"));
}

pub type View = ID3D11ShaderResourceView;
pub type Set = Vec<(&'static str, Vec<f32>)>;

/// Valeurs d'uniformes, chacune à plat : `set! { u_dt: [dt], u_wind: wind }`.
macro_rules! set {
    ($($name:ident: $value:expr),* $(,)?) => {
        vec![$((stringify!($name), Vec::from($value))),*]
    };
}
pub(super) use set;

/// Une à trois images de même taille, écrites ensemble.
pub struct Target {
    pub size: (u32, u32),
    pub views: Vec<View>,
    outputs: Vec<Option<ID3D11RenderTargetView>>,
    pub texture: ID3D11Texture2D,
}

pub struct Pair {
    pub read: Target,
    write: Target,
}

pub struct Gpu {
    device: ID3D11Device,
    context: ID3D11DeviceContext,
    vertex: ID3D11VertexShader,
    pixels: RefCell<HashMap<&'static str, ID3D11PixelShader>>,
    buffer: ID3D11Buffer,
    rows: usize,
    sampler: ID3D11SamplerState,
    raster: ID3D11RasterizerState,
}

/// Rend l'objet que Direct3D vient d'écrire.
fn made<T>(create: impl FnOnce(*mut Option<T>) -> Result<()>) -> Result<T> {
    let mut object = None;
    create(&mut object)?;
    object.ok_or_else(Error::empty)
}

/// Image fixe : le champ de distances du logo, l'écran de Windows. `pitch` : octets par ligne.
/// Fonction à part : la carte graphique la reçoit aussi d'un autre fil, sans arrêter le dessin.
pub fn still(
    device: &ID3D11Device,
    size: (u32, u32),
    format: DXGI_FORMAT,
    bytes: &[u8],
    pitch: u32,
) -> Result<View> {
    assert!(bytes.len() >= (pitch * size.1) as usize);
    view(
        device,
        &texture(
            device,
            size,
            format,
            D3D11_BIND_SHADER_RESOURCE,
            Some((bytes, pitch)),
        )?,
    )
}

fn texture(
    device: &ID3D11Device,
    size: (u32, u32),
    format: DXGI_FORMAT,
    bind: D3D11_BIND_FLAG,
    data: Option<(&[u8], u32)>,
) -> Result<ID3D11Texture2D> {
    let desc = D3D11_TEXTURE2D_DESC {
        Width: size.0,
        Height: size.1,
        MipLevels: 1,
        ArraySize: 1,
        Format: format,
        SampleDesc: DXGI_SAMPLE_DESC {
            Count: 1,
            Quality: 0,
        },
        Usage: D3D11_USAGE_DEFAULT,
        BindFlags: bind.0 as u32,
        ..Default::default()
    };
    let data = data.map(|(bytes, pitch)| D3D11_SUBRESOURCE_DATA {
        pSysMem: bytes.as_ptr().cast(),
        SysMemPitch: pitch,
        SysMemSlicePitch: 0,
    });
    // SAFETY: description et octets valides pendant l'appel.
    made(|out| unsafe {
        let data = data.as_ref().map(ptr::from_ref);
        device.CreateTexture2D(&desc, data, Some(out))
    })
}

fn view(device: &ID3D11Device, texture: &ID3D11Texture2D) -> Result<View> {
    // SAFETY: texture de cette carte graphique.
    made(|out| unsafe { device.CreateShaderResourceView(texture, None, Some(out)) })
}

impl Gpu {
    pub fn new(device: &ID3D11Device) -> Result<Self> {
        let rows = passes::SHOW.rows.max(passes::FLIGHT.rows);
        // SAFETY: descriptions valides pendant chaque appel, objets rendus vérifiés par `made`.
        unsafe {
            Ok(Self {
                context: device.GetImmediateContext()?,
                vertex: made(|out| device.CreateVertexShader(passes::VERTEX, None, Some(out)))?,
                pixels: RefCell::default(),
                buffer: made(|out| {
                    let room = D3D11_BUFFER_DESC {
                        ByteWidth: 16 * rows as u32,
                        Usage: D3D11_USAGE_DYNAMIC,
                        BindFlags: D3D11_BIND_CONSTANT_BUFFER.0 as u32,
                        CPUAccessFlags: D3D11_CPU_ACCESS_WRITE.0 as u32,
                        ..Default::default()
                    };
                    device.CreateBuffer(&room, None, Some(out))
                })?,
                rows,
                sampler: made(|out| {
                    let smooth = D3D11_SAMPLER_DESC {
                        Filter: D3D11_FILTER_MIN_MAG_MIP_LINEAR,
                        AddressU: D3D11_TEXTURE_ADDRESS_CLAMP,
                        AddressV: D3D11_TEXTURE_ADDRESS_CLAMP,
                        AddressW: D3D11_TEXTURE_ADDRESS_CLAMP,
                        ComparisonFunc: D3D11_COMPARISON_NEVER,
                        MaxLOD: f32::MAX,
                        ..Default::default()
                    };
                    device.CreateSamplerState(&smooth, Some(out))
                })?,
                raster: made(|out| {
                    let plain = D3D11_RASTERIZER_DESC {
                        FillMode: D3D11_FILL_SOLID,
                        CullMode: D3D11_CULL_NONE,
                        DepthClipEnable: true.into(),
                        ScissorEnable: true.into(),
                        ..Default::default()
                    };
                    device.CreateRasterizerState(&plain, Some(out))
                })?,
                device: device.clone(),
            })
        }
    }

    /// Pas de carte graphique : le processeur dessine, avec le « Basic Render Driver » de Windows.
    pub fn software(&self) -> bool {
        // SAFETY: simple question à la carte graphique.
        let card = self
            .device
            .cast::<IDXGIDevice>()
            .and_then(|d| unsafe { d.GetAdapter()?.GetDesc() });
        card.is_ok_and(|card| (card.VendorId, card.DeviceId) == (0x1414, 0x8c))
    }

    /// Ce format se lit-il entre deux pixels ? Facultatif pour les nombres de 32 bits.
    pub fn smooths(&self, format: DXGI_FORMAT) -> bool {
        // SAFETY: simple question à la carte graphique.
        let support = unsafe { self.device.CheckFormatSupport(format) }.unwrap_or_default();
        support & D3D11_FORMAT_SUPPORT_SHADER_SAMPLE.0 as u32 != 0
    }

    pub fn still(
        &self,
        size: (u32, u32),
        format: DXGI_FORMAT,
        bytes: &[u8],
        pitch: u32,
    ) -> Result<View> {
        still(&self.device, size, format, bytes, pitch)
    }

    pub fn target(&self, size: (u32, u32), count: usize, format: DXGI_FORMAT) -> Result<Target> {
        self.layers(size, &vec![format; count])
    }

    /// Chaque image a son format.
    pub fn layers(&self, size: (u32, u32), formats: &[DXGI_FORMAT]) -> Result<Target> {
        let bind = D3D11_BIND_SHADER_RESOURCE | D3D11_BIND_RENDER_TARGET;
        let textures = (formats.iter())
            .map(|&format| texture(&self.device, size, format, bind, None))
            .collect::<Result<Vec<_>>>()?;
        let (mut views, mut outputs) = (Vec::new(), Vec::new());
        for texture in &textures {
            views.push(view(&self.device, texture)?);
            // SAFETY: texture de cette carte graphique, créée pour cet usage.
            outputs.push(Some(made(|out| unsafe {
                self.device.CreateRenderTargetView(texture, None, Some(out))
            })?));
        }
        let texture = textures.into_iter().next().ok_or_else(Error::empty)?;
        let target = Target {
            size,
            views,
            outputs,
            texture,
        };
        self.clear(&target);
        Ok(target)
    }

    pub fn pair(&self, size: (u32, u32), count: usize, format: DXGI_FORMAT) -> Result<Pair> {
        Ok(Pair {
            read: self.target(size, count, format)?,
            write: self.target(size, count, format)?,
        })
    }

    pub fn clear(&self, target: &Target) {
        for output in target.outputs.iter().flatten() {
            // SAFETY: cible vivante de cette carte graphique.
            unsafe { self.context.ClearRenderTargetView(output, &[0.0; 4]) };
        }
    }

    /// Écrit une passe dans `to`, ou dans `area` seulement (pixels). Une valeur donnée deux fois :
    /// la dernière compte.
    pub fn draw(
        &self,
        to: &Target,
        shader: &'static Shader,
        sets: &[&Set],
        textures: &[(&str, &View)],
        area: Option<RECT>,
    ) -> Result<()> {
        let (w, h) = (to.size.0 as f32, to.size.1 as f32);
        let mut rows = vec![[0.0_f32; 4]; self.rows];
        let own = set! { u_res: [w, h] };
        for &(name, first, width, count) in shader.uniforms {
            let values = sets.iter().chain(&[&own]).rev().find_map(|set| {
                set.iter()
                    .rev()
                    .find(|(known, _)| *known == name)
                    .map(|(_, values)| values)
            });
            debug_assert!(
                values.is_some_and(|v| v.len() == width * count),
                "{} : {name} attend {width} × {count}",
                shader.name
            );
            for (row, value) in values
                .into_iter()
                .flat_map(|v| v.chunks(width))
                .enumerate()
                .take(count)
            {
                rows[first + row][..value.len()].copy_from_slice(value);
            }
        }
        let views: Vec<Option<View>> = (shader.textures.iter())
            .map(|name| {
                let found = textures.iter().find(|(known, _)| known == name);
                debug_assert!(found.is_some(), "{} : image {name} absente", shader.name);
                found.map(|(_, view)| (*view).clone())
            })
            .collect();
        let known = self.pixels.borrow().get(shader.name).cloned();
        let pixels = match known {
            Some(known) => known,
            None => {
                // SAFETY: code produit par le compilateur de Direct3D pendant la construction.
                let new = made(|out| unsafe {
                    self.device.CreatePixelShader(shader.code, None, Some(out))
                })?;
                self.pixels.borrow_mut().insert(shader.name, new.clone());
                new
            }
        };
        let whole = RECT {
            left: 0,
            top: 0,
            right: to.size.0 as i32,
            bottom: to.size.1 as i32,
        };
        // SAFETY: objets vivants de cette carte graphique ; le tampon a `rows` lignes de 16 octets.
        // La cible est posée avant les images à lire : l'une pouvait être l'autre à la passe d'avant.
        unsafe {
            let c = &self.context;
            let mut map = D3D11_MAPPED_SUBRESOURCE::default();
            c.Map(&self.buffer, 0, D3D11_MAP_WRITE_DISCARD, 0, Some(&mut map))?;
            ptr::copy_nonoverlapping(rows.as_ptr(), map.pData.cast(), rows.len());
            c.Unmap(&self.buffer, 0);
            c.OMSetRenderTargets(Some(&to.outputs), None);
            c.OMSetBlendState(None, None, u32::MAX);
            c.RSSetState(&self.raster);
            c.RSSetViewports(Some(&[D3D11_VIEWPORT {
                Width: w,
                Height: h,
                MaxDepth: 1.0,
                ..Default::default()
            }]));
            c.RSSetScissorRects(Some(&[area.unwrap_or(whole)]));
            c.IASetInputLayout(None);
            c.IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
            c.VSSetShader(&self.vertex, None);
            c.PSSetShader(&pixels, None);
            c.PSSetConstantBuffers(0, Some(&[Some(self.buffer.clone())]));
            c.PSSetSamplers(0, Some(&[Some(self.sampler.clone())]));
            c.PSSetShaderResources(0, Some(&views));
            c.Draw(3, 0);
            // Direct2D lira peut-être cette image ensuite.
            c.OMSetRenderTargets(None, None);
        }
        Ok(())
    }

    /// Écrit une passe à partir de l'image d'avant, puis la montre.
    pub fn turn(
        &self,
        pair: &mut Pair,
        shader: &'static Shader,
        sets: &[&Set],
        own: &str,
        textures: &[(&str, &View)],
    ) -> Result<()> {
        let mut all = vec![(own, &pair.read.views[0])];
        all.extend_from_slice(textures);
        self.draw(&pair.write, shader, sets, &all, None)?;
        std::mem::swap(&mut pair.read, &mut pair.write);
        Ok(())
    }

    /// Remplace l'image d'avant par ce que `draw` écrit.
    pub fn flip(
        &self,
        pair: &mut Pair,
        draw: impl FnOnce(&Target, &Target) -> Result<()>,
    ) -> Result<()> {
        draw(&pair.write, &pair.read)?;
        std::mem::swap(&mut pair.read, &mut pair.write);
        Ok(())
    }

    /// Attend que `target` soit vraiment peinte. Un point relu par le processeur : certains pilotes
    /// répondent à `D3D11_QUERY_EVENT` avant d'avoir fini.
    pub fn finish(&self, target: &Target) -> Result<()> {
        // SAFETY: textures vivantes de cette carte graphique, de même format ; un point existe toujours.
        unsafe {
            let mut desc = D3D11_TEXTURE2D_DESC::default();
            target.texture.GetDesc(&mut desc);
            (desc.Width, desc.Height, desc.BindFlags, desc.MiscFlags) = (1, 1, 0, 0);
            (desc.Usage, desc.CPUAccessFlags) =
                (D3D11_USAGE_STAGING, D3D11_CPU_ACCESS_READ.0 as u32);
            let point: ID3D11Texture2D =
                made(|out| self.device.CreateTexture2D(&desc, None, Some(out)))?;
            let corner = D3D11_BOX {
                right: 1,
                bottom: 1,
                back: 1,
                ..Default::default()
            };
            self.context.CopySubresourceRegion(
                &point,
                0,
                0,
                0,
                0,
                &target.texture,
                0,
                Some(&corner),
            );
            let mut map = D3D11_MAPPED_SUBRESOURCE::default();
            self.context
                .Map(&point, 0, D3D11_MAP_READ, 0, Some(&mut map))?;
            self.context.Unmap(&point, 0);
        }
        Ok(())
    }
}

/// L'écran tel que Windows le compose, donné par la carte graphique : quelques millisecondes, là où
/// une capture ordinaire en prend des centaines et gèle tout l'écran.
pub struct Mirror {
    screen: IDXGIOutputDuplication,
}

impl Mirror {
    /// Rien pour un écran tourné, en HDR, ou branché sur une autre carte graphique.
    pub fn new(device: &ID3D11Device, area: RECT) -> Option<Self> {
        // SAFETY: questions à la carte graphique, structures valides pendant chaque appel.
        unsafe {
            let adapter = device.cast::<IDXGIDevice>().ok()?.GetAdapter().ok()?;
            let output = (0..)
                .map_while(|i| adapter.EnumOutputs(i).ok())
                .find(|output| {
                    output.GetDesc().is_ok_and(|d| {
                        d.DesktopCoordinates == area && d.Rotation == DXGI_MODE_ROTATION_IDENTITY
                    })
                })?;
            let wide = output
                .cast::<IDXGIOutput6>()
                .and_then(|output| output.GetDesc1());
            if wide.is_ok_and(|d| d.ColorSpace == DXGI_COLOR_SPACE_RGB_FULL_G2084_NONE_P2020) {
                return None;
            }
            let screen = output
                .cast::<IDXGIOutput1>()
                .ok()?
                .DuplicateOutput(device)
                .ok()?;
            Some(Self { screen })
        }
    }

    /// L'image du moment, gardée à part ; rien si Windows n'en a pas composé d'ici `wait` ms.
    /// Elle n'est rendue qu'au regard suivant : tant qu'on la tient, Windows ne recopie rien.
    pub fn look(&mut self, device: &ID3D11Device, wait: u32) -> Result<Option<View>> {
        let (mut info, mut frame) = (DXGI_OUTDUPL_FRAME_INFO::default(), None);
        // SAFETY: structures de sortie valides ; rendre une image qu'on n'a pas est une erreur sans suite.
        unsafe {
            let _ = self.screen.ReleaseFrame();
            match self.screen.AcquireNextFrame(wait, &mut info, &mut frame) {
                Err(error) if error.code() == DXGI_ERROR_WAIT_TIMEOUT => return Ok(None),
                other => other?,
            }
            // La toute première image est noire, ou ne porte que le pointeur.
            match frame.filter(|_| info.LastPresentTime != 0) {
                Some(frame) => keep(device, &frame.cast()?).map(Some),
                None => Ok(None),
            }
        }
    }
}

/// Une copie de cette image, qui reste sur la carte graphique.
fn keep(device: &ID3D11Device, frame: &ID3D11Texture2D) -> Result<View> {
    // SAFETY: textures vivantes de la même carte graphique, de même taille et de même format.
    unsafe {
        let mut desc = D3D11_TEXTURE2D_DESC::default();
        frame.GetDesc(&mut desc);
        // Un écran HDR peut rendre des nombres à virgule, que l'encre lirait de travers.
        if desc.Format != DXGI_FORMAT_B8G8R8A8_UNORM {
            return Err(Error::empty());
        }
        let kept = texture(
            device,
            (desc.Width, desc.Height),
            desc.Format,
            D3D11_BIND_SHADER_RESOURCE,
            None,
        )?;
        device.GetImmediateContext()?.CopyResource(&kept, frame);
        view(device, &kept)
    }
}
