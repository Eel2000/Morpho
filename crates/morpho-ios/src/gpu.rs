//! Shows CPU-rastered frames on a `CAMetalLayer`: Skia draws into a shared
//! `MTLBuffer`, a blit copies it into the next drawable, which is presented.

use objc2::rc::Retained;
use objc2::runtime::ProtocolObject;
use objc2_metal::{
    MTLBlitCommandEncoder, MTLBuffer, MTLCommandBuffer, MTLCommandEncoder, MTLCommandQueue,
    MTLCreateSystemDefaultDevice, MTLDevice, MTLDrawable, MTLOrigin, MTLPixelFormat,
    MTLResourceOptions, MTLSize, MTLTexture,
};
use objc2_quartz_core::{CAMetalDrawable, CAMetalLayer};

pub struct Gpu {
    device: Retained<ProtocolObject<dyn MTLDevice>>,
    queue: Retained<ProtocolObject<dyn MTLCommandQueue>>,
    buffer: Option<Retained<ProtocolObject<dyn MTLBuffer>>>,
}

/// Row stride of the shared buffer: 64-byte aligned, which Metal's blits
/// handle fastest.
fn row_bytes(width: usize) -> usize {
    (width * 4).div_ceil(64) * 64
}

impl Gpu {
    pub fn new() -> Option<Gpu> {
        let device = MTLCreateSystemDefaultDevice()?;
        let queue = device.newCommandQueue()?;
        Some(Gpu {
            device,
            queue,
            buffer: None,
        })
    }

    /// Sets the layer up for this device: BGRA (what Skia writes), not
    /// framebuffer-only (the drawable is a blit target), opaque.
    pub fn configure(&self, layer: &CAMetalLayer) {
        layer.setDevice(Some(&self.device));
        layer.setPixelFormat(MTLPixelFormat::BGRA8Unorm);
        layer.setFramebufferOnly(false);
        layer.setOpaque(true);
    }

    /// Draws one frame: `draw(pixels, width, height, row_bytes)` fills the
    /// buffer in premultiplied BGRA, at the drawable's size. Returns false
    /// when nothing was presented.
    pub fn present(
        &mut self,
        layer: &CAMetalLayer,
        draw: impl FnOnce(&mut [u8], i32, i32, usize) -> bool,
    ) -> bool {
        let Some(drawable) = layer.nextDrawable() else {
            return false;
        };
        let texture = drawable.texture();
        let (width, height) = (texture.width(), texture.height());
        if width == 0 || height == 0 {
            return false;
        }
        let stride = row_bytes(width);
        let len = stride * height;
        if self.buffer.as_ref().is_none_or(|b| b.length() < len) {
            self.buffer = self
                .device
                .newBufferWithLength_options(len, MTLResourceOptions::StorageModeShared);
        }
        let Some(buffer) = &self.buffer else {
            return false;
        };
        // SAFETY: a shared buffer's contents are CPU-visible and at least
        // `len` bytes long. The GPU is not using it: the previous frame's
        // copy was waited for below.
        let pixels =
            unsafe { std::slice::from_raw_parts_mut(buffer.contents().as_ptr().cast::<u8>(), len) };
        if !draw(pixels, width as i32, height as i32, stride) {
            return false;
        }

        let Some(commands) = self.queue.commandBuffer() else {
            return false;
        };
        let Some(blit) = commands.blitCommandEncoder() else {
            return false;
        };
        // SAFETY: the source region lies inside the buffer and the
        // destination is the whole texture, both BGRA8.
        unsafe {
            blit.copyFromBuffer_sourceOffset_sourceBytesPerRow_sourceBytesPerImage_sourceSize_toTexture_destinationSlice_destinationLevel_destinationOrigin(
                buffer,
                0,
                stride,
                len,
                MTLSize { width, height, depth: 1 },
                &texture,
                0,
                0,
                MTLOrigin { x: 0, y: 0, z: 0 },
            );
        }
        blit.endEncoding();
        let drawable: &ProtocolObject<dyn MTLDrawable> = ProtocolObject::from_ref(&*drawable);
        commands.presentDrawable(drawable);
        commands.commit();
        // One buffer: wait for the copy before the next frame writes it.
        // The copy is short; a ring of buffers can replace the wait later.
        commands.waitUntilCompleted();
        true
    }
}
