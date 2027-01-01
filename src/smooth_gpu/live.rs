//! The two passes run for real, without a window, on every graphics card of the computer, the
//! software one too, and compared with the same filter made by the processor (`resample_with`).

use eframe::wgpu::util::DeviceExt;

use super::*;

/// How far a channel may be from the processor's, of 255: the rounding to 8 bits (0.5), that of
/// the picture between the passes (16-bit floats: up to 0.25 for a value over 1, a little more
/// once the columns' weights, some of them negative, add it up) and the card's own sine in the
/// weights. A pass run with the other one's numbers is tens of levels away.
const LIMIT: f32 = 2.0;

/// A made-up picture, RGBA.
struct Photo {
    size: [usize; 2],
    rgba: Vec<u8>,
    out: [u32; 2],
}

/// Different along the rows (red: a ramp and thin lines) and along the columns (green), blue
/// different everywhere.
fn photo(size: [usize; 2], out: [u32; 2]) -> Photo {
    let level = |at: usize, of: usize, every: usize| (at * 200 / of + if at.is_multiple_of(every) { 55 } else { 0 }) as u8;
    let rgba = (0..size[0] * size[1]).map(|i| (i % size[0], i / size[0])).flat_map(|(x, y)| [level(x, size[0], 5), level(y, size[1], 7), (x * 7 + y * 13) as u8, 255]).collect();
    Photo { size, rgba, out }
}

fn texture(device: &wgpu::Device, size: [u32; 2], format: wgpu::TextureFormat, usage: wgpu::TextureUsages) -> wgpu::Texture {
    device.create_texture(&descriptor(size, format, usage))
}

fn descriptor(size: [u32; 2], format: wgpu::TextureFormat, usage: wgpu::TextureUsages) -> wgpu::TextureDescriptor<'static> {
    wgpu::TextureDescriptor {
        label: None,
        size: wgpu::Extent3d { width: size[0], height: size[1], depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage,
        view_formats: &[],
    }
}

/// The photos filtered on the card, all in one encoder: the RGBA of each, `out` pixels. A card that
/// does not end within the usual limit of the tests is an error, not a wait without end.
fn on_card(device: &wgpu::Device, queue: &wgpu::Queue, filter: &Filter, photos: &[&Photo], mitchell: bool) -> Result<Vec<Vec<u8>>, wgpu::PollError> {
    use wgpu::TextureUsages as Use;
    let mut encoder = device.create_command_encoder(&Default::default());
    // As the slots: larger than what is asked. A row of `GRAIN` pixels is also the 256 bytes, or
    // a multiple, that a copy to a buffer wants.
    let grown = |size: [u32; 2]| size.map(|v| v.next_multiple_of(GRAIN));
    let mut copies = Vec::new();
    for p in photos {
        let size = p.size.map(|v| v as u32);
        let source = device.create_texture_with_data(queue, &descriptor(size, OUT, Use::TEXTURE_BINDING), wgpu::util::TextureDataOrder::LayerMajor, &p.rgba);
        let plan = plan(size, egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)), p.out, mitchell);
        let mid = texture(device, grown([p.out[0], plan.rows]), MID, Use::RENDER_ATTACHMENT | Use::TEXTURE_BINDING);
        let result = texture(device, grown(p.out), OUT, Use::RENDER_ATTACHMENT | Use::COPY_SRC);
        let view = |t: &wgpu::Texture| t.create_view(&Default::default());
        let work = Work { source: &view(&source), mid: &view(&mid), result: &view(&result), uniforms: &Filter::uniforms(device), plan: &plan, out: p.out, mitchell };
        filter.passes(device, queue, &mut encoder, &work);
        let row = result.width() * 4;
        let copy = device.create_buffer(&wgpu::BufferDescriptor { label: None, size: row as u64 * result.height() as u64, usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ, mapped_at_creation: false });
        let layout = wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(row), rows_per_image: None };
        encoder.copy_texture_to_buffer(result.as_image_copy(), wgpu::TexelCopyBufferInfo { buffer: &copy, layout }, result.size());
        copies.push((copy, row as usize, p.out.map(|v| v as usize)));
    }
    queue.submit([encoder.finish()]);
    copies.iter().for_each(|(copy, ..)| copy.map_async(wgpu::MapMode::Read, .., |r| r.unwrap()));
    device.poll(wgpu::PollType::Wait { submission_index: None, timeout: Some(crate::test_wait::limit(crate::test_wait::SECS)) })?;
    let pixels = |(copy, row, out): &(wgpu::Buffer, usize, [usize; 2])| {
        let bytes = copy.get_mapped_range(..).unwrap();
        bytes.chunks(*row).take(out[1]).flat_map(|r| &r[..out[0] * 4]).copied().collect()
    };
    Ok(copies.iter().map(pixels).collect())
}

/// The farthest a channel of `card` is from the processor's.
fn worst(p: &Photo, card: &[u8], mitchell: bool) -> f32 {
    let out = p.out.map(|v| v as usize);
    assert_eq!(card.len(), out[0] * out[1] * 4);
    let mut worst: f32 = 0.0;
    for channel in 0..4 {
        let grey: Vec<f32> = p.rgba.iter().skip(channel).step_by(4).map(|v| *v as f32).collect();
        let right = resample_with(&grey, p.size, out, mitchell);
        worst = right.iter().zip(card.iter().skip(channel).step_by(4)).map(|(r, c)| (r - *c as f32).abs()).fold(worst, f32::max);
    }
    worst
}

/// The passes come out as the processor makes them, one picture alone and two of different sizes
/// in the same encoder. In Windows 10 the software DirectX 12 ran the rows pass with the numbers
/// of the columns pass: a photo squashed at the top, with vertical lines under it.
#[test]
#[ignore = "needs a graphics card, or Windows' software one"]
fn smooth_live_passes_as_the_processor() {
    let rt = tokio::runtime::Runtime::new().unwrap();
    // On Windows DirectX 12 alone, which always lists the software card too.
    let backends = if cfg!(windows) { wgpu::Backends::DX12 } else { wgpu::Backends::VULKAN };
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor { backends, ..wgpu::InstanceDescriptor::new_without_display_handle() });
    let cards = rt.block_on(instance.enumerate_adapters(backends));
    assert!(!cards.is_empty(), "no graphics card for {backends:?}: nothing was tried");
    let (wide, tall) = (photo([96, 64], [60, 25]), photo([50, 120], [31, 47]));
    let (mut wrong, mut software) = (Vec::new(), false);
    for card in &cards {
        let i = card.get_info();
        let name = format!("{} ({:?}, {:?}, driver {} {})", i.name, i.device_type, i.backend, i.driver, i.driver_info);
        eprintln!("graphics card: {name}");
        software |= i.device_type == wgpu::DeviceType::Cpu;
        let (device, queue) = rt.block_on(card.request_device(&Default::default())).unwrap_or_else(|e| panic!("{name}: {e}"));
        let filter = Filter::new(&device);
        for mitchell in [false, true] {
            for photos in [&[&wide][..], &[&tall], &[&wide, &tall]] {
                let made = on_card(&device, &queue, &filter, photos, mitchell).unwrap_or_else(|e| panic!("{name}: {e}"));
                for (p, made) in photos.iter().zip(made) {
                    let away = worst(p, &made, mitchell);
                    let what = format!("{:?} made {:?}, {} in the encoder, mitchell {mitchell}: {away:.2} levels away", p.size, p.out, photos.len());
                    eprintln!("  {what}");
                    if away > LIMIT {
                        wrong.push(format!("{name}: {what}"));
                    }
                }
            }
        }
    }
    assert!(wrong.is_empty(), "not as the processor makes it:\n{}", wrong.join("\n"));
    assert!(software || !cfg!(windows), "the software DirectX 12 was not among the cards: not tried");
}
