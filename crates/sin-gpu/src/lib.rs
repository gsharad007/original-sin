//! Edits drawn on the graphics card.
//!
//! A photo goes up to the card once. Each recipe is then drawn by one
//! shader and the picture read back, where the CPU would work through every
//! pixel itself. Software renderers are refused unless asked for: they do
//! the same work on the CPU, only slower.
//!
//! The card is only ever reached through wgpu's safe interface. An error it
//! reports marks it broken, and the callers draw on the CPU from then on.
//!
//! A photo of 16 bits a channel goes up at its depth, so pushing its
//! shadows shows the steps it was taken with, not those of 8 bits. Where
//! the card blends 16-bit levels it keeps them as they are; elsewhere they
//! go up as plain numbers and one pass on the card turns them into half
//! floats, which keep eleven bits or more. Either way nothing is converted
//! pixel by pixel on the CPU.

#![forbid(unsafe_code)]

mod plan;

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use image::{DynamicImage, ImageBuffer, Rgba, RgbaImage};
pub use plan::Plan;
use sin_cast::SaturatingFrom;

/// Pixels of 16 bits a channel.
pub type Deep = ImageBuffer<Rgba<u16>, Vec<u16>>;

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
/// Deep photos as they are, on cards that blend 16-bit levels.
const EXACT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Unorm;
/// Deep photos' levels as plain numbers, to be widened on the card.
const LEVELS: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Uint;
/// Deep photos widened, on other cards.
const HALF: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;

/// A graphics card ready to develop photos.
pub struct Gpu {
    device: wgpu::Device,
    queue: wgpu::Queue,
    pipeline: wgpu::RenderPipeline,
    /// Turns 16-bit levels into half floats.
    widen: wgpu::RenderPipeline,
    sampler: wgpu::Sampler,
    /// How deep photos are kept: [`EXACT`] or [`HALF`].
    deep: wgpu::TextureFormat,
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
    /// What it takes on the card.
    bytes: u64,
}

impl Photo {
    fn of(texture: &wgpu::Texture, size: (u32, u32), format: wgpu::TextureFormat) -> Self {
        let per_pixel = u64::from(format.block_copy_size(None).unwrap_or(4));
        let bytes = u64::from(size.0) * u64::from(size.1) * per_pixel;
        Self { view: texture.create_view(&wgpu::TextureViewDescriptor::default()), size, bytes }
    }

    /// The photo's width and height in pixels.
    #[must_use]
    pub const fn size(&self) -> (u32, u32) {
        self.size
    }

    /// How much of the card's memory it takes.
    #[must_use]
    pub const fn bytes(&self) -> u64 {
        self.bytes
    }
}

impl Gpu {
    /// The graphics card wgpu finds, if any; a software renderer only when
    /// `software` allows it.
    #[must_use]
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
        let deep = deep_format(&adapter);
        let largest = adapter.limits().max_texture_dimension_2d;
        Self::ready(device_of(&adapter, deep)?, info.name, largest, deep)
    }

    /// The card with its shaders built; `None` if a shader is refused.
    fn ready(
        (device, queue): (wgpu::Device, wgpu::Queue),
        name: String,
        largest: u32,
        deep: wgpu::TextureFormat,
    ) -> Option<Self> {
        let broken = Arc::new(AtomicBool::new(false));
        let flag = Arc::clone(&broken);
        device.on_uncaptured_error(Arc::new(move |_| flag.store(true, Ordering::Relaxed)));
        let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
        let pipeline =
            pipeline_of(&device, include_str!("develop.wgsl"), ("corner", "developed"), FORMAT);
        let widen = pipeline_of(&device, include_str!("widen.wgsl"), ("corner", "widened"), HALF);
        if pollster::block_on(scope.pop()).is_some() {
            return None;
        }
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        Some(Self { device, queue, pipeline, widen, sampler, deep, name, largest, broken })
    }

    /// What the card calls itself.
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Puts a photo on the card at its depth; `None` when it is too big
    /// for it.
    #[must_use]
    pub fn upload_picture(&self, image: &DynamicImage) -> Option<Photo> {
        if image.color().bytes_per_pixel() > image.color().channel_count() {
            self.upload_deep(&image.to_rgba16())
        } else {
            self.upload(&image.to_rgba8())
        }
    }

    /// Puts a photo of 8 bits a channel on the card; `None` when it is too
    /// big for it.
    #[must_use]
    pub fn upload(&self, image: &RgbaImage) -> Option<Photo> {
        let texture = self.put(FORMAT, image.dimensions(), image.as_raw())?;
        Some(Photo::of(&texture, image.dimensions(), FORMAT))
    }

    /// Puts a photo of 16 bits a channel on the card, as it is where the
    /// card blends such levels, else widened to half floats on the card.
    #[must_use]
    pub fn upload_deep(&self, image: &Deep) -> Option<Photo> {
        let (size, levels) = (image.dimensions(), bytemuck::cast_slice(image.as_raw()));
        if self.deep == EXACT {
            let texture = self.put(EXACT, size, levels)?;
            return Some(Photo::of(&texture, size, EXACT));
        }
        let raw = self.put(LEVELS, size, levels)?;
        let usage = wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING;
        let wide = self.texture_of(HALF, size, usage);
        let view = raw.create_view(&wgpu::TextureViewDescriptor::default());
        let entries = [entry(0, wgpu::BindingResource::TextureView(&view))];
        let layout = self.widen.get_bind_group_layout(0);
        let described =
            wgpu::BindGroupDescriptor { label: None, layout: &layout, entries: &entries };
        let bindings = self.device.create_bind_group(&described);
        let mut encoder =
            self.device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        draw(&mut encoder, (&self.widen, &bindings), &wide);
        self.queue.submit([encoder.finish()]);
        (!self.is_broken()).then(|| Photo::of(&wide, size, HALF))
    }

    /// A texture of `format` holding these bytes; `None` when the picture
    /// is empty or too big for the card.
    fn put(
        &self,
        format: wgpu::TextureFormat,
        size: (u32, u32),
        bytes: &[u8],
    ) -> Option<wgpu::Texture> {
        if size.0 == 0 || size.1 == 0 || size.0.max(size.1) > self.largest || self.is_broken() {
            return None;
        }
        let texture = self.texture_of(format, size, wgpu::TextureUsages::TEXTURE_BINDING);
        let layout = wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(format.block_copy_size(None)? * size.0),
            rows_per_image: None,
        };
        self.queue.write_texture(texture.as_image_copy(), bytes, layout, extent(size));
        Some(texture)
    }

    /// The photo drawn as `plan` says, or `None` if the card failed, when
    /// the CPU should draw it instead.
    #[must_use]
    pub fn develop(&self, photo: &Photo, plan: &Plan) -> Option<RgbaImage> {
        if plan.size.0.max(plan.size.1) > self.largest || self.is_broken() {
            return None;
        }
        let target = self.texture_of(FORMAT, plan.size, wgpu::TextureUsages::RENDER_ATTACHMENT);
        let mut encoder =
            self.device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        draw(&mut encoder, (&self.pipeline, &self.bindings(photo, plan)), &target);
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
            size: u64::saturating_from(plan::UNIFORMS),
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
        Some(mapped.chunks(padded).flat_map(|row| row.iter().take(width)).copied().collect())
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

/// How deep photos are kept on this card: as they are where it blends
/// 16-bit levels, else as half floats.
fn deep_format(adapter: &wgpu::Adapter) -> wgpu::TextureFormat {
    let features = adapter.get_texture_format_features(EXACT);
    let usages = wgpu::TextureUsages::TEXTURE_BINDING
        | wgpu::TextureUsages::COPY_DST
        | wgpu::TextureUsages::COPY_SRC;
    let exact = adapter.features().contains(wgpu::Features::TEXTURE_FORMAT_16BIT_NORM)
        && features.flags.contains(wgpu::TextureFormatFeatureFlags::FILTERABLE)
        && features.allowed_usages.contains(usages);
    if exact { EXACT } else { HALF }
}

/// The card's device, able to keep deep photos as `deep` says.
fn device_of(
    adapter: &wgpu::Adapter,
    deep: wgpu::TextureFormat,
) -> Option<(wgpu::Device, wgpu::Queue)> {
    let features = if deep == EXACT {
        wgpu::Features::TEXTURE_FORMAT_16BIT_NORM
    } else {
        wgpu::Features::empty()
    };
    let wanted = wgpu::DeviceDescriptor {
        required_limits: adapter.limits(),
        required_features: features,
        ..Default::default()
    };
    pollster::block_on(adapter.request_device(&wanted)).ok()
}

/// A shader drawing one triangle over the whole picture, from `corner`
/// and `colour`, its entry points, into a picture of `format`.
fn pipeline_of(
    device: &wgpu::Device,
    shader: &str,
    (corner, colour): (&str, &str),
    format: wgpu::TextureFormat,
) -> wgpu::RenderPipeline {
    let source = wgpu::ShaderSource::Wgsl(shader.into());
    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: None, source });
    let write_mask = wgpu::ColorWrites::ALL;
    let targets = [Some(wgpu::ColorTargetState { format, blend: None, write_mask })];
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: None,
        layout: None,
        vertex: vertex(&module, corner),
        fragment: Some(fragment(&module, colour, &targets)),
        primitive: wgpu::PrimitiveState::default(),
        depth_stencil: None,
        multisample: wgpu::MultisampleState::default(),
        multiview_mask: None,
        cache: None,
    })
}

/// Where the triangle's corners come from: `entry` in `module`.
fn vertex<'a>(module: &'a wgpu::ShaderModule, entry: &'a str) -> wgpu::VertexState<'a> {
    wgpu::VertexState {
        module,
        entry_point: Some(entry),
        compilation_options: wgpu::PipelineCompilationOptions::default(),
        buffers: &[],
    }
}

/// What colours each pixel of the triangle: `entry` in `module`.
fn fragment<'a>(
    module: &'a wgpu::ShaderModule,
    entry: &'a str,
    targets: &'a [Option<wgpu::ColorTargetState>],
) -> wgpu::FragmentState<'a> {
    wgpu::FragmentState {
        module,
        entry_point: Some(entry),
        compilation_options: wgpu::PipelineCompilationOptions::default(),
        targets,
    }
}

/// Draws `pipeline`'s triangle into `target`.
fn draw(
    encoder: &mut wgpu::CommandEncoder,
    (pipeline, bindings): (&wgpu::RenderPipeline, &wgpu::BindGroup),
    target: &wgpu::Texture,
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
    pass.set_pipeline(pipeline);
    pass.set_bind_group(0, bindings, &[]);
    pass.draw(0..3, 0..1);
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
