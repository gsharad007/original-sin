//! Edits drawn on the graphics card.
//!
//! A photo goes up to the card once. Each recipe is then drawn by one
//! shader and the picture read back, where the CPU would work through every
//! pixel itself. Software renderers are refused unless asked for: they do
//! the same work on the CPU, only slower.
//!
//! The card is only ever reached through wgpu's safe interface. An error it
//! reports marks it broken, and the callers draw on the CPU from then on.

#![forbid(unsafe_code)]

mod plan;

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use image::RgbaImage;
pub use plan::Plan;

/// Renderers that draw on the CPU; wgpu does not always say so itself.
const SOFTWARE: [&str; 7] = [
    "llvmpipe",
    "softpipe",
    "lavapipe",
    "swiftshader",
    "microsoft basic render",
    "gdi generic",
    "mesa offscreen",
];

/// Photos and developed pictures are kept as plain bytes.
const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;
/// The tone tables keep the fractions of their levels.
const TABLES: wgpu::TextureFormat = wgpu::TextureFormat::Rgba32Float;

/// A graphics card ready to develop photos.
pub struct Gpu {
    device: wgpu::Device,
    queue: wgpu::Queue,
    pipeline: wgpu::RenderPipeline,
    sampler: wgpu::Sampler,
    name: String,
    /// The longest side of a picture the card takes.
    largest: u32,
    /// Set once the card has reported an error.
    broken: Arc<AtomicBool>,
}

/// A photo on the card, developed again at each change of its recipe.
pub struct Photo {
    view: wgpu::TextureView,
    size: (u32, u32),
}

impl Photo {
    pub const fn size(&self) -> (u32, u32) {
        self.size
    }
}

impl Gpu {
    /// The graphics card wgpu finds, if any; a software renderer only when
    /// `software` allows it.
    pub fn find(software: bool) -> Option<Self> {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
        let options = wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            ..Default::default()
        };
        let adapter = pollster::block_on(instance.request_adapter(&options)).ok()?;
        let info = adapter.get_info();
        let on_cpu = info.device_type == wgpu::DeviceType::Cpu || is_software(&info.name);
        if on_cpu && !software {
            return None;
        }
        let limits = adapter.limits();
        let wanted =
            wgpu::DeviceDescriptor { required_limits: limits.clone(), ..Default::default() };
        let (device, queue) = pollster::block_on(adapter.request_device(&wanted)).ok()?;
        Self::ready(device, queue, info.name, limits.max_texture_dimension_2d)
    }

    /// The card with its shader built; `None` if the shader is refused.
    fn ready(device: wgpu::Device, queue: wgpu::Queue, name: String, largest: u32) -> Option<Self> {
        let broken = Arc::new(AtomicBool::new(false));
        let flag = Arc::clone(&broken);
        device.on_uncaptured_error(Arc::new(move |_| flag.store(true, Ordering::Relaxed)));
        let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
        let pipeline = pipeline(&device);
        if pollster::block_on(scope.pop()).is_some() {
            return None;
        }
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        Some(Self { device, queue, pipeline, sampler, name, largest, broken })
    }

    /// What the card calls itself.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Puts a photo on the card; `None` when it is too big for it.
    pub fn upload(&self, image: &RgbaImage) -> Option<Photo> {
        let size = image.dimensions();
        if size.0 == 0 || size.1 == 0 || size.0.max(size.1) > self.largest || self.is_broken() {
            return None;
        }
        let texture = self.texture(size, wgpu::TextureUsages::TEXTURE_BINDING);
        let layout = wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(4 * size.0),
            rows_per_image: None,
        };
        self.queue.write_texture(texture.as_image_copy(), image.as_raw(), layout, extent(size));
        Some(Photo { view: texture.create_view(&wgpu::TextureViewDescriptor::default()), size })
    }

    /// The photo drawn as `plan` says, or `None` if the card failed, when
    /// the CPU should draw it instead.
    pub fn develop(&self, photo: &Photo, plan: &Plan) -> Option<RgbaImage> {
        if plan.size.0.max(plan.size.1) > self.largest || self.is_broken() {
            return None;
        }
        let target = self.texture(plan.size, wgpu::TextureUsages::RENDER_ATTACHMENT);
        let mut encoder =
            self.device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        self.draw(&mut encoder, &target, &self.bindings(photo, plan));
        let rows = Rows::new(plan.size);
        let buffer = self.read_back(&mut encoder, &target, rows);
        self.queue.submit([encoder.finish()]);
        let pixels = self.collect(&buffer, rows)?;
        let image = RgbaImage::from_raw(plan.size.0, plan.size.1, pixels)?;
        (!self.is_broken()).then_some(image)
    }

    fn is_broken(&self) -> bool {
        self.broken.load(Ordering::Relaxed)
    }

    fn texture(&self, size: (u32, u32), usage: wgpu::TextureUsages) -> wgpu::Texture {
        self.texture_of(FORMAT, size, usage)
    }

    fn texture_of(
        &self,
        format: wgpu::TextureFormat,
        size: (u32, u32),
        usage: wgpu::TextureUsages,
    ) -> wgpu::Texture {
        self.device.create_texture(&wgpu::TextureDescriptor {
            label: None,
            size: extent(size),
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: usage | wgpu::TextureUsages::COPY_DST | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        })
    }

    /// The plan's numbers and tables, and the photo, as the shader reads
    /// them.
    fn bindings(&self, photo: &Photo, plan: &Plan) -> wgpu::BindGroup {
        let uniforms = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: plan::UNIFORMS as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        self.queue.write_buffer(&uniforms, 0, &plan.uniforms());
        let tables = self.tables(plan);
        let entries = [
            entry(0, uniforms.as_entire_binding()),
            entry(1, wgpu::BindingResource::TextureView(&photo.view)),
            entry(2, wgpu::BindingResource::TextureView(&tables)),
            entry(3, wgpu::BindingResource::Sampler(&self.sampler)),
        ];
        let layout = self.pipeline.get_bind_group_layout(0);
        self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &layout,
            entries: &entries,
        })
    }

    /// The plan's tone tables on the card, as one row of 256 pixels.
    fn tables(&self, plan: &Plan) -> wgpu::TextureView {
        let size = (256, 1);
        let texture = self.texture_of(TABLES, size, wgpu::TextureUsages::TEXTURE_BINDING);
        let layout = wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(16 * size.0),
            rows_per_image: None,
        };
        let pixels = plan.table_pixels();
        self.queue.write_texture(texture.as_image_copy(), &pixels, layout, extent(size));
        texture.create_view(&wgpu::TextureViewDescriptor::default())
    }

    fn draw(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        target: &wgpu::Texture,
        bindings: &wgpu::BindGroup,
    ) {
        let view = target.create_view(&wgpu::TextureViewDescriptor::default());
        let colour = wgpu::RenderPassColorAttachment {
            view: &view,
            depth_slice: None,
            resolve_target: None,
            ops: wgpu::Operations {
                load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                store: wgpu::StoreOp::Store,
            },
        };
        let attachments = [Some(colour)];
        let described =
            wgpu::RenderPassDescriptor { color_attachments: &attachments, ..Default::default() };
        let mut pass = encoder.begin_render_pass(&described);
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, bindings, &[]);
        pass.draw(0..3, 0..1);
    }

    fn read_back(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        target: &wgpu::Texture,
        rows: Rows,
    ) -> wgpu::Buffer {
        let buffer = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: u64::from(rows.padded) * u64::from(rows.size.1),
            usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let layout = wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(rows.padded),
            rows_per_image: None,
        };
        let copy = wgpu::TexelCopyBufferInfo { buffer: &buffer, layout };
        encoder.copy_texture_to_buffer(target.as_image_copy(), copy, extent(rows.size));
        buffer
    }

    /// Waits for the picture and takes it off the card, without the
    /// padding at the end of each row.
    fn collect(&self, buffer: &wgpu::Buffer, rows: Rows) -> Option<Vec<u8>> {
        let (sender, receiver) = std::sync::mpsc::channel();
        buffer.map_async(wgpu::MapMode::Read, .., move |mapped| {
            sender.send(mapped).ok();
        });
        self.device.poll(wgpu::PollType::wait_indefinitely()).ok()?;
        receiver.recv().ok()?.ok()?;
        let mapped = buffer.get_mapped_range(..).ok()?;
        let (padded, width) = (usize::try_from(rows.padded).ok()?, rows.width_bytes());
        Some(mapped.chunks(padded).flat_map(|row| &row[..width]).copied().collect())
    }
}

/// The rows of a picture read back: each padded to what copies need.
#[derive(Clone, Copy)]
struct Rows {
    size: (u32, u32),
    padded: u32,
}

impl Rows {
    const fn new(size: (u32, u32)) -> Self {
        Self { size, padded: (4 * size.0).next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT) }
    }

    fn width_bytes(self) -> usize {
        4 * usize::try_from(self.size.0).unwrap_or(0)
    }
}

/// The shader, drawing one triangle over the whole picture.
fn pipeline(device: &wgpu::Device) -> wgpu::RenderPipeline {
    let source = wgpu::ShaderSource::Wgsl(include_str!("develop.wgsl").into());
    let module = device
        .create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("develop"), source });
    let write_mask = wgpu::ColorWrites::ALL;
    let targets = [Some(wgpu::ColorTargetState { format: FORMAT, blend: None, write_mask })];
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("develop"),
        layout: None,
        vertex: vertex(&module),
        fragment: Some(fragment(&module, &targets)),
        primitive: wgpu::PrimitiveState::default(),
        depth_stencil: None,
        multisample: wgpu::MultisampleState::default(),
        multiview_mask: None,
        cache: None,
    })
}

/// Where the triangle's corners come from.
fn vertex(module: &wgpu::ShaderModule) -> wgpu::VertexState<'_> {
    wgpu::VertexState {
        module,
        entry_point: Some("corner"),
        compilation_options: wgpu::PipelineCompilationOptions::default(),
        buffers: &[],
    }
}

/// What colours each pixel of the triangle.
fn fragment<'a>(
    module: &'a wgpu::ShaderModule,
    targets: &'a [Option<wgpu::ColorTargetState>],
) -> wgpu::FragmentState<'a> {
    wgpu::FragmentState {
        module,
        entry_point: Some("developed"),
        compilation_options: wgpu::PipelineCompilationOptions::default(),
        targets,
    }
}

const fn entry(binding: u32, resource: wgpu::BindingResource<'_>) -> wgpu::BindGroupEntry<'_> {
    wgpu::BindGroupEntry { binding, resource }
}

const fn extent((width, height): (u32, u32)) -> wgpu::Extent3d {
    wgpu::Extent3d { width, height, depth_or_array_layers: 1 }
}

/// Whether a renderer's name says it draws on the CPU.
fn is_software(name: &str) -> bool {
    let name = name.to_lowercase();
    SOFTWARE.iter().any(|software| name.contains(software))
}

#[cfg(test)]
mod tests;
