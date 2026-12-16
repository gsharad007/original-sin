use std::sync::atomic::Ordering;

use image::RgbaImage;
use sin_cast::SaturatingFrom;

use super::plan::Plan;
use super::{FORMAT, Gpu, Photo, Rows, TABLES, draw, entry, extent, plan};

impl Gpu {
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

    pub(super) fn is_broken(&self) -> bool {
        self.broken.load(Ordering::Relaxed)
    }

    pub(super) fn texture_of(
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
    pub(super) fn bindings(&self, photo: &Photo, plan: &Plan) -> wgpu::BindGroup {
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
    pub(super) fn tables(&self, plan: &Plan) -> wgpu::TextureView {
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
    pub(super) fn collect(&self, buffer: &wgpu::Buffer, rows: Rows) -> Option<Vec<u8>> {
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
