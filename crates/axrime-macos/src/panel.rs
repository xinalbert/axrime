use std::ffi::c_void;
use std::slice;

use axrime_egui::{Locale, PanelAction};
use egui::{Context, Pos2, RawInput, Rect, Vec2, ViewportId};
use egui_wgpu::{Renderer, RendererOptions, ScreenDescriptor};
use wgpu::{Device, Queue, Surface, SurfaceConfiguration};

use crate::{InputSession, Text, axrime_session_key};

struct Panel {
    surface: Surface<'static>,
    device: Device,
    queue: Queue,
    config: SurfaceConfiguration,
    renderer: Renderer,
    context: Context,
    locale: Locale,
    regions: Vec<(Rect, PanelAction)>,
}

impl Panel {
    unsafe fn new(layer: *mut c_void, languages: &str) -> Result<Self, Box<dyn std::error::Error>> {
        let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor {
            backends: wgpu::Backends::METAL,
            ..Default::default()
        });
        // SAFETY: AppKit retains this CAMetalLayer until after axrime_panel_free.
        let surface = unsafe {
            instance.create_surface_unsafe(wgpu::SurfaceTargetUnsafe::CoreAnimationLayer(layer))?
        };
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            compatible_surface: Some(&surface),
            ..Default::default()
        }))?;
        let (device, queue) = pollster::block_on(adapter.request_device(&Default::default()))?;
        let mut config = surface
            .get_default_config(&adapter, 1, 1)
            .ok_or("missing Metal surface configuration")?;
        config.alpha_mode = wgpu::CompositeAlphaMode::PostMultiplied;
        if surface
            .get_capabilities(&adapter)
            .formats
            .contains(&wgpu::TextureFormat::Bgra8Unorm)
        {
            config.format = wgpu::TextureFormat::Bgra8Unorm;
        }
        let renderer = Renderer::new(&device, config.format, RendererOptions::default());
        let context = Context::default();
        axrime_egui::set_system_fonts(&context, languages.lines());
        Ok(Self {
            surface,
            device,
            queue,
            config,
            renderer,
            context,
            locale: Locale::new(languages.lines()),
            regions: Vec::new(),
        })
    }

    fn draw(
        &mut self,
        session: &InputSession,
        scale: f32,
        dark: bool,
    ) -> Result<(), wgpu::SurfaceError> {
        self.regions.clear();
        let Some(page) = session.session.view().page else {
            return Ok(());
        };
        let size = axrime_egui::size(page, session.appearance.layout);
        let width = (size.x * scale).round() as u32;
        let height = (size.y * scale).round() as u32;
        if self.config.width != width || self.config.height != height {
            self.config.width = width;
            self.config.height = height;
            self.surface.configure(&self.device, &self.config);
        }
        let frame = match self.surface.get_current_texture() {
            Err(wgpu::SurfaceError::Lost | wgpu::SurfaceError::Outdated) => {
                self.surface.configure(&self.device, &self.config);
                self.surface.get_current_texture()?
            }
            result => result?,
        };
        let mut input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)),
            ..Default::default()
        };
        input
            .viewports
            .entry(ViewportId::ROOT)
            .or_default()
            .native_pixels_per_point = Some(scale);
        self.context
            .set_visuals(if session.appearance.theme.is_dark(dark) {
                egui::Visuals::dark()
            } else {
                egui::Visuals::light()
            });
        let output = self.context.run(input, |context| {
            self.regions = axrime_egui::candidates(
                context,
                page,
                &self.locale,
                session.appearance,
                dark,
                true,
            );
        });
        let primitives = self
            .context
            .tessellate(output.shapes, output.pixels_per_point);
        let screen = ScreenDescriptor {
            size_in_pixels: [width, height],
            pixels_per_point: output.pixels_per_point,
        };
        for (id, texture) in &output.textures_delta.set {
            self.renderer
                .update_texture(&self.device, &self.queue, *id, texture);
        }
        let mut encoder = self.device.create_command_encoder(&Default::default());
        let commands = self.renderer.update_buffers(
            &self.device,
            &self.queue,
            &mut encoder,
            &primitives,
            &screen,
        );
        let view = frame.texture.create_view(&Default::default());
        {
            let pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                ..Default::default()
            });
            self.renderer
                .render(&mut pass.forget_lifetime(), &primitives, &screen);
        }
        self.queue
            .submit(commands.into_iter().chain([encoder.finish()]));
        frame.present();
        for id in &output.textures_delta.free {
            self.renderer.free_texture(id);
        }
        Ok(())
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn axrime_panel_new(layer: *mut c_void, languages: Text) -> *mut Panel {
    if layer.is_null() {
        return std::ptr::null_mut();
    }
    // SAFETY: Objective-C provides an NSData-backed UTF-8 span, valid for this call.
    let languages = unsafe { slice::from_raw_parts(languages.bytes, languages.len) };
    let languages = std::str::from_utf8(languages).unwrap_or_default();
    // SAFETY: The AppKit host retains the layer across the panel's lifetime.
    match unsafe { Panel::new(layer, languages) } {
        Ok(panel) => Box::into_raw(Box::new(panel)),
        Err(error) => {
            eprintln!("AxRime candidate panel: {error}");
            std::ptr::null_mut()
        }
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn axrime_panel_free(panel: *mut Panel) {
    if !panel.is_null() {
        // SAFETY: AppKit holds the sole handle returned by axrime_panel_new.
        drop(unsafe { Box::from_raw(panel) });
    }
}

#[repr(C)]
struct PanelSize {
    width: f32,
    height: f32,
}

#[unsafe(no_mangle)]
extern "C" fn axrime_session_panel_size(session: &InputSession) -> PanelSize {
    let size = session.session.view().page.map_or(Vec2::ZERO, |page| {
        axrime_egui::size(page, session.appearance.layout)
    });
    PanelSize {
        width: size.x,
        height: size.y,
    }
}

#[unsafe(no_mangle)]
extern "C" fn axrime_panel_draw(
    panel: &mut Panel,
    session: &InputSession,
    scale: f32,
    dark: bool,
) -> bool {
    match panel.draw(session, scale, dark) {
        Ok(()) => true,
        Err(error) => {
            eprintln!("AxRime candidate panel: {error}");
            false
        }
    }
}

#[unsafe(no_mangle)]
extern "C" fn axrime_panel_click(
    panel: &Panel,
    session: &mut InputSession,
    x: f32,
    y: f32,
) -> bool {
    let Some(action) = axrime_egui::action_at(&panel.regions, Pos2::new(x, y)) else {
        return false;
    };
    let scalar = match action {
        PanelAction::Select(index) => '1' as u32 + index as u32,
        PanelAction::PreviousPage => 0xf72c,
        PanelAction::NextPage => 0xf72d,
    };
    axrime_session_key(session, scalar)
}
